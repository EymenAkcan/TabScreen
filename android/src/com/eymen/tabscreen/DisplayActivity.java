package com.eymen.tabscreen;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.Locale;

/**
 * Native fullscreen viewer.
 *
 * Chrome on this tablet is 70 (no WebCodecs), so the stream is decoded by
 * MediaCodec and drawn straight onto SurfaceViews.
 *
 * The MT6580 hardware decoder tops out at 1280x720, so a 1280x800 stream
 * arrives as two stacked 1280x400 slices, each with its own decoder and
 * SurfaceView. The slices are laid out in a vertical column with equal weight,
 * which reproduces the picture 1:1 on the 1280x800 panel.
 */
public class DisplayActivity extends Activity implements RawStream.Listener {

    private static final String TAG = "tabscreen.display";
    private static final long RETRY_MS = 1200;
    private static final int MAX_PARTS = 4;

    private final Handler main = new Handler(Looper.getMainLooper());

    private final H264Decoder[] decoders = new H264Decoder[MAX_PARTS];
    private final SurfaceView[] views = new SurfaceView[MAX_PARTS];
    private final Surface[] surfaces = new Surface[MAX_PARTS];

    private FrameLayout root;
    private LinearLayout column;
    private TextView status;

    private RawStream stream;
    private String host;
    private int port;
    private int wantW;
    private int wantH;
    private int wantFps;
    private int wantBitrate;
    private int streamW;
    private int streamH;
    private int parts = 1;
    private int partH = 720;
    private boolean wantSettingsOnce;
    private boolean touchInput;
    private final int[] slotIds = {-1, -1};
    private final float[] slotX = {0.5f, 0.5f};
    private final float[] slotY = {0.5f, 0.5f};
    private long touchSent;
    private boolean rebuilding;

    private long lastReconnect;

    private long lastDecoded;
    private long lastDropped;
    private long lastReceived;

    private long progressAt;
    private long lastKeyAsk;
    private long wdReceived;
    private long wdDecoded;
    private long netFrames;
    private long pushNanos;
    private long netShown;

    // Per-slice bookkeeping: one wedged decoder is enough to freeze half of the
    // picture, and the aggregate counters hide it.
    private final long[] partDecodedSeen = new long[MAX_PARTS];
    private final long[] partReceivedSeen = new long[MAX_PARTS];
    private final long[] partProgressAt = new long[MAX_PARTS];
    private final long[] partWarmUntil = new long[MAX_PARTS];
    private final long[] lastPartDecoded = new long[MAX_PARTS];
    private final long[] lastPartDropped = new long[MAX_PARTS];

    /**
     * Watches decode progress per slice. A wedge looks like "frames keep
     * arriving for this slice, nothing comes out of its decoder", which the MTK
     * codec never recovers from on its own: it needs a fresh codec instance plus
     * an IDR. Without this the bottom (or top) half of the picture freezes while
     * the other half keeps moving.
     */
    private final Runnable watchdog = new Runnable() {
        @Override
        public void run() {
            long now = System.currentTimeMillis();
            long received = 0;
            long decoded = 0;
            boolean wantKey = false;
            for (int i = 0; i < MAX_PARTS; i++) {
                H264Decoder d = decoders[i];
                if (d == null) {
                    continue;
                }
                received += d.receivedCount();
                decoded += d.decodedCount();
                long dec = d.decodedCount();
                long rec = d.receivedCount();
                long drop = d.droppedCount();
                if (drop > lastPartDropped[i]) {
                    // A dropped delta frame leaves the codec without its
                    // reference: the picture shows block artefacts until the
                    // next IDR. Ask for one right away.
                    lastPartDropped[i] = drop;
                    wantKey = true;
                }
                if (partProgressAt[i] == 0) {
                    partProgressAt[i] = now;
                }
                if (dec > partDecodedSeen[i]) {
                    partDecodedSeen[i] = dec;
                    partReceivedSeen[i] = rec;
                    partProgressAt[i] = now;
                } else if (rec > partReceivedSeen[i] && now - partProgressAt[i] > 700) {
                    if (partDecodedSeen[i] == 0 && now < partWarmUntil[i]) {
                        // The codec is still warming up: MediaCodec start plus
                        // the first IDR takes about a second here, and resetting
                        // mid-start restarts that wait forever at 800p.
                        wantKey = true;
                    } else {
                        Log.w(TAG, "parca " + i + " tikandi, decoder yeniden baslatiliyor");
                        partReceivedSeen[i] = rec;
                        partDecodedSeen[i] = dec;
                        partProgressAt[i] = now;
                        partWarmUntil[i] = now + 2500;
                        Surface s = surfaces[i];
                        if (s != null && s.isValid()) {
                            d.reset(s, streamW, partH);
                        }
                        wantKey = true;
                    }
                }
            }
            if (received > wdReceived || decoded > wdDecoded) {
                wdReceived = received;
                wdDecoded = decoded;
                progressAt = now;
            } else if (stream != null && now - progressAt > 900) {
                wantKey = true;
            }
            if (wantKey && stream != null && now - lastKeyAsk > 700) {
                lastKeyAsk = now;
                send("{\"t\":\"key\"}");
            }
            main.postDelayed(this, 250);
        }
    };

    private final Runnable stats = new Runnable() {
        @Override
        public void run() {
            long decoded = 0;
            long dropped = 0;
            long received = 0;
            StringBuilder perPart = new StringBuilder();
            for (int i = 0; i < MAX_PARTS; i++) {
                H264Decoder d = decoders[i];
                if (d != null) {
                    long partDec = d.decodedCount() - lastPartDecoded[i];
                    lastPartDecoded[i] = d.decodedCount();
                    decoded += d.decodedCount();
                    dropped += d.droppedCount();
                    received += d.receivedCount();
                    perPart.append(" p").append(i).append('=').append(partDec);
                }
            }
            long net = netFrames;
            Log.i(TAG, "net=" + (net - netShown) + "/s in=" + (received - lastReceived)
                    + "/s dec=" + (decoded - lastDecoded)
                    + "/s drop=" + (dropped - lastDropped)
                    + " push=" + (pushNanos / 1000000) + "ms "
                    + streamW + "x" + streamH + " p" + parts
                    + (parts > 1 ? perPart.toString() : "")
                    + (touchInput ? " touch=" + touchSent : ""));
            netShown = net;
            pushNanos = 0;
            lastReceived = received;
            lastDecoded = decoded;
            lastDropped = dropped;
            main.postDelayed(this, 1000);
        }
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        immersive();

        Intent intent = getIntent();
        host = intent.getStringExtra("ip");
        port = intent.getIntExtra("port", 8099);
        wantW = intent.getIntExtra("w", 1280);
        wantH = intent.getIntExtra("h", 800);
        wantFps = intent.getIntExtra("fps", 30);
        wantBitrate = intent.getIntExtra("bitrate", 16000000);
        // Tablet touch only drives the PC mouse when the user asked for it in
        // the settings screen. Default: the tablet is a passive display.
        touchInput = intent.getBooleanExtra("touch", false);

        FrameLayout rootView = new FrameLayout(this);
        rootView.setBackgroundColor(0xFF000000);
        root = rootView;

        column = new LinearLayout(this);
        column.setOrientation(LinearLayout.VERTICAL);
        root.addView(column, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT));

        status = new TextView(this);
        status.setTextColor(0xFFB6F7C1);
        status.setTextSize(12);
        status.setPadding(24, 18, 24, 18);
        root.addView(status, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT));

        setContentView(root);
        if (touchInput) {
            installGestures();
        }
        rebuildViews();
    }

    // ------------------------------------------------------------ stream ----

    private boolean anySurface() {
        for (int i = 0; i < MAX_PARTS; i++) {
            if (surfaces[i] != null && surfaces[i].isValid()) {
                return true;
            }
        }
        return false;
    }

    /** True when any of the first `count` slices lacks a surface or a decoder. */
    private boolean missingDecoder(int count) {
        for (int i = 0; i < count; i++) {
            if (decoders[i] == null || surfaces[i] == null || !surfaces[i].isValid()) {
                return true;
            }
        }
        return false;
    }

    private void connect() {
        if (!anySurface() || host == null) {
            return;
        }
        if (stream != null) {
            return;
        }
        lastReconnect = System.currentTimeMillis();
        stream = new RawStream(host, port, this);
        wantSettingsOnce = true;
        stream.start();
        setStatus("baglaniyor " + host + ":" + port);
    }

    private void scheduleReconnect(String why) {
        releaseDecoders();
        setStatus("baglanti yok: " + why + "\nyeniden deneniyor...");
        long wait = RETRY_MS - (System.currentTimeMillis() - lastReconnect);
        main.postDelayed(new Runnable() {
            @Override
            public void run() {
                if (anySurface()) {
                    connect();
                }
            }
        }, Math.max(200, wait));
    }

    @Override
    public void onConfig(final int w, final int h, final int fps, final int wantParts,
                         final int wantPartH) {
        main.post(new Runnable() {
            @Override
            public void run() {
                if (w <= 0 || h <= 0) {
                    return;
                }
                if (wantSettingsOnce && stream != null) {
                    wantSettingsOnce = false;
                    stream.send(String.format(Locale.US,
                            "{\"t\":\"set\",\"w\":%d,\"h\":%d,\"fps\":%d,\"bitrate\":%d}",
                            wantW, wantH, wantFps, wantBitrate));
                }
                if (w != wantW || h != wantH) {
                    // A config left over from the last session (or the PC's own
                    // default). Our set request is already on the wire: rebuilding
                    // the decoders here would only restart them for nothing.
                    Log.i(TAG, "cfg atlandi " + w + "x" + h);
                    return;
                }
                int n = wantParts < 1 ? 1 : (wantParts > MAX_PARTS ? MAX_PARTS : wantParts);
                int ph = wantPartH > 0 ? wantPartH : Math.max(16, h / n);
                if (w != streamW || h != streamH || n != parts || ph != partH
                        || missingDecoder(n)) {
                    // Also rebuild when the decoders are gone: a reconnect
                    // releases them, and without this every frame after a
                    // server restart was dropped and the screen stayed black.
                    Log.i(TAG, "cozunurluk " + w + "x" + h + " / " + n + " parca");
                    streamW = w;
                    streamH = h;
                    parts = n;
                    partH = ph;
                    rebuildViews();
                }
                setStatus(w + "x" + h + " @ " + fps + " fps");
            }
        });
    }

    @Override
    public void onFrame(byte[] data, int off, int len, boolean key, int part) {
        netFrames++;
        if (part < 0 || part >= MAX_PARTS) {
            return;
        }
        H264Decoder d = decoders[part];
        if (d == null) {
            return;
        }
        long t0 = System.nanoTime();
        d.push(data, off, len, key);
        pushNanos += System.nanoTime() - t0;
    }

    @Override
    public void onClosed(final RawStream self, final String reason) {
        main.post(new Runnable() {
            @Override
            public void run() {
                // Clearing `stream` is what allows connect() to run again: it
                // bails out while a stream object exists. Without this the app
                // stayed black forever after the PC side restarted, and only a
                // force-stop brought the picture back.
                if (stream != self) {
                    return;
                }
                stream = null;
                scheduleReconnect(reason);
            }
        });
    }

    private void send(String json) {
        RawStream s = stream;
        if (s != null) {
            s.send(json);
        }
    }

    private final Runnable hideStatus = new Runnable() {
        @Override
        public void run() {
            status.setText("");
        }
    };

    private void setStatus(final String text) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            status.setText(text);
        } else {
            main.post(new Runnable() {
                @Override
                public void run() {
                    status.setText(text);
                }
            });
        }
        main.removeCallbacks(hideStatus);
        main.postDelayed(hideStatus, 4000);
    }

    // ------------------------------------------------------------- views ----

    private void releaseDecoders() {
        for (int i = 0; i < MAX_PARTS; i++) {
            H264Decoder d = decoders[i];
            if (d != null) {
                d.release();
                decoders[i] = null;
            }
        }
    }

    /** Rebuilds one SurfaceView + decoder per slice, stacked top to bottom. */
    private void rebuildViews() {
        rebuilding = true;
        releaseDecoders();
        for (int i = 0; i < MAX_PARTS; i++) {
            surfaces[i] = null;
            if (views[i] != null) {
                views[i].getHolder().removeCallback(viewHolders(i));
                views[i] = null;
            }
        }
        column.removeAllViews();

        final int count = parts < 1 ? 1 : parts;
        for (int i = 0; i < count; i++) {
            final int index = i;
            SurfaceView v = new SurfaceView(this);
            v.setKeepScreenOn(true);
            v.getHolder().addCallback(viewHolders(i));
            column.addView(v, new LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f));
            views[i] = v;
            partDecodedSeen[i] = 0;
            partReceivedSeen[i] = 0;
            lastPartDecoded[i] = 0;
            lastPartDropped[i] = 0;
            partProgressAt[i] = System.currentTimeMillis();
            partWarmUntil[i] = System.currentTimeMillis() + 2500;
            if (streamW > 0 && streamH > 0) {
                decoders[i] = new H264Decoder();
                Surface s = surfaces[i];
                if (s != null && s.isValid()) {
                    decoders[i].reset(s, streamW, partH);
                }
            }
        }
        rebuilding = false;
    }

    /** Callback objects, one per slot, so the index survives the async surface. */
    private final SurfaceHolder.Callback[] holders = new SurfaceHolder.Callback[MAX_PARTS];

    private SurfaceHolder.Callback viewHolders(final int index) {
        if (holders[index] == null) {
            holders[index] = new SurfaceHolder.Callback() {
                @Override
                public void surfaceCreated(SurfaceHolder holder) {
                    attach(index, holder.getSurface());
                }

                @Override
                public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
                    attach(index, holder.getSurface());
                }

                @Override
                public void surfaceDestroyed(SurfaceHolder holder) {
                    detach(index);
                }
            };
        }
        return holders[index];
    }

    private void attach(int index, Surface surface) {
        surfaces[index] = surface;
        H264Decoder d = decoders[index];
        if (d == null && streamW > 0) {
            // A reconnect released the decoders but the surfaces are still
            // alive, so no surfaceCreated follows: build the decoder here.
            d = new H264Decoder();
            decoders[index] = d;
        }
        if (d != null && streamW > 0) {
            d.reset(surface, streamW, partH);
        }
        if (stream == null) {
            connect();
        }
    }

    private void detach(int index) {
        surfaces[index] = null;
        H264Decoder d = decoders[index];
        if (d != null) {
            d.release();
            decoders[index] = null;
        }
        if (!rebuilding && stream != null) {
            stream.stop();
            stream = null;
        }
    }

    // ----------------------------------------------------------- gestures ----

    private float downX;
    private float downY;
    private float lastY;
    private boolean dragged;
    private boolean multi;
    private boolean longFired;

    private final Runnable longPress = new Runnable() {
        @Override
        public void run() {
            if (!dragged && !multi) {
                longFired = true;
                send("{\"t\":\"up\",\"b\":0}");   // cancel the held left button
                send("{\"t\":\"click\",\"b\":1}"); // context menu
            }
        }
    };

    private void installGestures() {
        column.setOnTouchListener(new View.OnTouchListener() {
            @Override
            public boolean onTouch(View v, MotionEvent e) {
                handle(e);
                return true;
            }
        });
    }

    private void handle(MotionEvent e) {
        if (touchInput) {
            handleTouch(e);
        } else {
            handleMouse(e);
        }
    }

    /**
     * Touch mode: the tablet sends real touch contacts to the PC, mapped onto
     * the virtual screen. Windows treats them as a touchscreen on the second
     * monitor, so apps react where the finger is and the PC mouse cursor stays
     * put. Two fingers = two contacts.
     */
    private void handleTouch(MotionEvent e) {
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
            case MotionEvent.ACTION_POINTER_DOWN: {
                int index = e.getActionIndex();
                int slot = touchSlot(e.getPointerId(index));
                if (slot >= 0) {
                    sendTouch("d", slot, e.getX(index), e.getY(index));
                }
                break;
            }

            case MotionEvent.ACTION_MOVE: {
                int count = Math.min(e.getPointerCount(), 2);
                for (int i = 0; i < count; i++) {
                    int slot = touchSlot(e.getPointerId(i));
                    if (slot >= 0) {
                        sendTouch("m", slot, e.getX(i), e.getY(i));
                    }
                }
                break;
            }

            case MotionEvent.ACTION_POINTER_UP:
            case MotionEvent.ACTION_UP: {
                int index = e.getActionIndex();
                int id = e.getPointerId(index);
                int slot = findTouchSlot(id);
                if (slot >= 0) {
                    sendTouch("u", slot, e.getX(index), e.getY(index));
                    slotIds[slot] = -1;
                }
                break;
            }

            case MotionEvent.ACTION_CANCEL:
                releaseTouches();
                break;

            default:
                break;
        }
    }

    private int findTouchSlot(int pointerId) {
        for (int i = 0; i < slotIds.length; i++) {
            if (slotIds[i] == pointerId) {
                return i;
            }
        }
        return -1;
    }

    private int touchSlot(int pointerId) {
        int found = findTouchSlot(pointerId);
        if (found >= 0) {
            return found;
        }
        for (int i = 0; i < slotIds.length; i++) {
            if (slotIds[i] < 0) {
                slotIds[i] = pointerId;
                return i;
            }
        }
        return -1;
    }

    private void sendTouch(String phase, int slot, float x, float y) {
        slotX[slot] = nx(x);
        slotY[slot] = ny(y);
        touchSent++;
        if (touchSent <= 6) {
            Log.i(TAG, "touch " + phase + " i=" + slot + " " + fmt(slotX[slot]) + "," + fmt(slotY[slot]));
        }
        String json = "{\"t\":\"touch\",\"ph\":\"" + phase + "\",\"i\":" + slot
                + ",\"x\":" + fmt(slotX[slot]) + ",\"y\":" + fmt(slotY[slot]) + "}";
        RawStream s = stream;
        if (s == null) {
            return;
        }
        if ("m".equals(phase)) {
            // Only the newest position of a contact matters.
            s.sendMove(slot, json);
        } else {
            s.send(json);
        }
    }

    private void releaseTouches() {
        for (int i = 0; i < slotIds.length; i++) {
            if (slotIds[i] >= 0) {
                send("{\"t\":\"touch\",\"ph\":\"u\",\"i\":" + i
                        + ",\"x\":" + fmt(slotX[i]) + ",\"y\":" + fmt(slotY[i]) + "}");
                slotIds[i] = -1;
            }
        }
    }

    private void handleMouse(MotionEvent e) {
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                downX = e.getX();
                downY = e.getY();
                lastY = downY;
                dragged = false;
                multi = false;
                longFired = false;
                main.postDelayed(longPress, 520);
                send("{\"t\":\"mv\",\"x\":" + fmt(nx(e.getX())) + ",\"y\":" + fmt(ny(e.getY())) + "}");
                send("{\"t\":\"dn\",\"b\":0}");
                break;

            case MotionEvent.ACTION_POINTER_DOWN:
                multi = true;
                main.removeCallbacks(longPress);
                send("{\"t\":\"up\",\"b\":0}");
                lastY = averageY(e);
                break;

            case MotionEvent.ACTION_POINTER_UP:
                lastY = averageY(e);
                break;

            case MotionEvent.ACTION_MOVE:
                if (multi || e.getPointerCount() > 1) {
                    float y = averageY(e);
                    float dy = (lastY - y) / 40f;
                    if (Math.abs(dy) > 0.04f) {
                        send("{\"t\":\"wheel\",\"dy\":" + fmt(dy) + "}");
                        lastY = y;
                    }
                } else {
                    if (Math.abs(e.getX() - downX) > 12 || Math.abs(e.getY() - downY) > 12) {
                        dragged = true;
                        main.removeCallbacks(longPress);
                    }
                    send("{\"t\":\"mv\",\"x\":" + fmt(nx(e.getX())) + ",\"y\":" + fmt(ny(e.getY())) + "}");
                }
                break;

            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL:
                main.removeCallbacks(longPress);
                if (multi || longFired) {
                    multi = false;
                    longFired = false;
                    break;
                }
                send("{\"t\":\"up\",\"b\":0}");
                break;

            default:
                break;
        }
    }

    private static float averageY(MotionEvent e) {
        float sum = 0;
        for (int i = 0; i < e.getPointerCount(); i++) {
            sum += e.getY(i);
        }
        return sum / Math.max(1, e.getPointerCount());
    }

    private static String fmt(float value) {
        return String.format(Locale.US, "%.4f", value);
    }

    /** The video fills the column, so view coordinates map straight across. */
    private float nx(float viewX) {
        int w = column.getWidth();
        return w <= 0 ? 0f : clamp01(viewX / w);
    }

    private float ny(float viewY) {
        int h = column.getHeight();
        return h <= 0 ? 0f : clamp01(viewY / h);
    }

    private static float clamp01(float v) {
        return v < 0 ? 0 : (v > 1 ? 1 : v);
    }

    // ------------------------------------------------------------- window ----

    private void immersive() {
        View decor = getWindow().getDecorView();
        // Non-sticky on purpose: with IMMERSIVE_STICKY the first Back press is
        // eaten by the system to reveal the bars, so leaving the stream back to
        // the settings took two presses. Here one Back returns to the list.
        decor.setSystemUiVisibility(
                View.SYSTEM_UI_FLAG_IMMERSIVE
                        | View.SYSTEM_UI_FLAG_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                        | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                        | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            immersive();
        }
    }

    @Override
    protected void onPause() {
        main.removeCallbacks(stats);
        main.removeCallbacks(watchdog);
        if (touchInput) {
            releaseTouches();
        }
        if (stream != null) {
            stream.stop();
            stream = null;
        }
        releaseDecoders();
        super.onPause();
    }

    @Override
    protected void onResume() {
        super.onResume();
        main.removeCallbacks(watchdog);
        main.postDelayed(watchdog, 400);
        main.removeCallbacks(stats);
        main.postDelayed(stats, 1200);
    }

    @Override
    protected void onDestroy() {
        releaseDecoders();
        super.onDestroy();
    }
}
