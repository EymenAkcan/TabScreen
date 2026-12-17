package com.eymen.tabscreen;

import android.app.Activity;
import android.content.Intent;
import android.graphics.SurfaceTexture;
import android.opengl.GLES11Ext;
import android.opengl.GLES20;
import android.opengl.GLSurfaceView;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.View;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.TextView;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.FloatBuffer;
import java.util.Locale;

import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;

/**
 * Native fullscreen viewer.
 *
 * Chrome on this tablet is 70 (no WebCodecs), so the stream is decoded by
 * MediaCodec and composited with GL.
 *
 * The MT6580 hardware decoder tops out at 1280x720, so a 1280x800 stream
 * arrives as two stacked 1280x400 slices, each with its own decoder. Each
 * slice decodes into its own SurfaceTexture and a single GLSurfaceView draws
 * both in one frame: with two independent SurfaceViews the halves were often
 * one frame apart on fast motion (video) and the picture looked split at the
 * seam. One present keeps them together.
 */
public class DisplayActivity extends Activity implements RawStream.Listener {

    private static final String TAG = "tabscreen.display";
    private static final long RETRY_MS = 1200;
    private static final int MAX_PARTS = 4;

    private final Handler main = new Handler(Looper.getMainLooper());

    private final H264Decoder[] decoders = new H264Decoder[MAX_PARTS];
    private final Surface[] surfaces = new Surface[MAX_PARTS];

    private FrameLayout root;
    private GLSurfaceView gl;
    private StreamRenderer renderer;
    private TextView status;
    private boolean paused;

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

    private long lastReconnect;

    private long lastDecoded;
    private long lastDropped;
    private long lastReceived;
    private long lastMixed;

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
            long mixed = renderer.mixedPresents;
            Log.i(TAG, "net=" + (net - netShown) + "/s in=" + (received - lastReceived)
                    + "/s dec=" + (decoded - lastDecoded)
                    + "/s drop=" + (dropped - lastDropped)
                    + " mix=" + (mixed - lastMixed)
                    + " push=" + (pushNanos / 1000000) + "ms "
                    + streamW + "x" + streamH + " p" + parts
                    + (parts > 1 ? perPart.toString() : "")
                    + (touchInput ? " touch=" + touchSent : ""));
            netShown = net;
            lastMixed = mixed;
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
        Strings.en = getSharedPreferences("tabscreen", MODE_PRIVATE).getBoolean("en", true);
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

        renderer = new StreamRenderer();
        gl = new GLSurfaceView(this);
        gl.setEGLContextClientVersion(2);
        gl.setRenderer(renderer);
        // Frames arrive only when a decoder produced one: draw on demand
        // instead of burning the weak GPU at the panel refresh rate.
        gl.setRenderMode(GLSurfaceView.RENDERMODE_WHEN_DIRTY);
        root.addView(gl, new FrameLayout.LayoutParams(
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
        setStatus(Strings.t("baglaniyor ", "connecting ") + host + ":" + port);
    }

    private void scheduleReconnect(String why) {
        releaseDecoders();
        setStatus(Strings.t("baglanti yok: ", "no connection: ") + why
                + Strings.t("\nyeniden deneniyor...", "\nretrying..."));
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

    /**
     * Drops the decoders and asks the GL thread for fresh textures. The
     * decoders come back asynchronously through attach() once the new
     * SurfaceTextures exist.
     */
    private void rebuildViews() {
        releaseDecoders();
        for (int i = 0; i < MAX_PARTS; i++) {
            surfaces[i] = null;
            partDecodedSeen[i] = 0;
            partReceivedSeen[i] = 0;
            lastPartDecoded[i] = 0;
            lastPartDropped[i] = 0;
            partProgressAt[i] = System.currentTimeMillis();
            partWarmUntil[i] = System.currentTimeMillis() + 2500;
        }
        renderer.configure(parts < 1 ? 1 : parts,
                streamW > 0 ? streamW : 1280,
                partH > 0 ? partH : 720);
    }

    /** New SurfaceTexture for slice `index`: (re)start its decoder. */
    private void attach(int index, Surface surface) {
        if (paused || surface == null || !surface.isValid()) {
            return;
        }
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
        gl.setOnTouchListener(new View.OnTouchListener() {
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

    /** The video fills the whole view, so view coordinates map straight across. */
    private float nx(float viewX) {
        int w = gl.getWidth();
        return w <= 0 ? 0f : clamp01(viewX / w);
    }

    private float ny(float viewY) {
        int h = gl.getHeight();
        return h <= 0 ? 0f : clamp01(viewY / h);
    }

    private static float clamp01(float v) {
        return v < 0 ? 0 : (v > 1 ? 1 : v);
    }

    // ---------------------------------------------------------------- gl ----

    /** One decoded slice: its SurfaceTexture and the Surface fed to the decoder. */
    private static final class Part {
        int texId;
        volatile SurfaceTexture tex;
        volatile Surface surface;
        volatile boolean pending;
        boolean haveFrame;
        final float[] matrix = new float[16];
    }

    /**
     * Draws every slice texture into one GL frame.
     *
     * With one SurfaceView per slice the two decoders present independently,
     * so on fast motion one half was regularly one frame ahead: the picture
     * looked split at the seam. Both textures are latched and drawn in the
     * same onDrawFrame here, so they always belong to the same present.
     */
    private final class StreamRenderer implements GLSurfaceView.Renderer,
            SurfaceTexture.OnFrameAvailableListener {
        private final Part[] glParts = new Part[MAX_PARTS];
        private final FloatBuffer quad;

        // Desired layout: written by the main thread, read on the GL thread.
        private volatile int wantParts = 1;
        private volatile int streamW = 1280;
        private volatile int partH = 720;

        private int texW = -1;
        private int texH = -1;
        private int viewW = 1280;
        private int viewH = 800;

        private int program;
        private int aPos;
        private int aTex;
        private int uTexMatrix;
        private boolean ready;

        // GL thread: when only one half has a new frame, wait briefly for the
        // other one instead of presenting a mixed frame.
        private long waitSince;
        private boolean retryPosted;
        /** Presents that had to show one stale half (timeout or dead half). */
        volatile long mixedPresents;

        StreamRenderer() {
            for (int i = 0; i < MAX_PARTS; i++) {
                glParts[i] = new Part();
            }
            ByteBuffer bb = ByteBuffer.allocateDirect(4 * 4 * 4);
            bb.order(ByteOrder.nativeOrder());
            quad = bb.asFloatBuffer();
            quad.put(new float[]{
                    -1, -1, 0, 0,
                    1, -1, 1, 0,
                    -1, 1, 0, 1,
                    1, 1, 1, 1,
            });
            quad.position(0);
        }

        /** Main thread: new stream layout, or the same one after a reconnect. */
        void configure(int parts, int w, int ph) {
            wantParts = parts < 1 ? 1 : (parts > MAX_PARTS ? MAX_PARTS : parts);
            streamW = w;
            partH = ph;
            gl.queueEvent(new Runnable() {
                @Override
                public void run() {
                    setupTextures();
                    gl.requestRender();
                }
            });
        }

        /** Main thread: drop every texture (pause). Runs on the GL thread. */
        void releaseAll() {
            gl.queueEvent(new Runnable() {
                @Override
                public void run() {
                    for (int i = 0; i < MAX_PARTS; i++) {
                        releasePart(glParts[i]);
                    }
                    texW = -1;
                    texH = -1;
                }
            });
        }

        // GL thread.
        private void releasePart(Part p) {
            if (p.surface != null) {
                p.surface.release();
                p.surface = null;
            }
            if (p.tex != null) {
                p.tex.release();
                p.tex = null;
            }
            if (p.texId != 0) {
                int[] id = {p.texId};
                GLES20.glDeleteTextures(1, id, 0);
                p.texId = 0;
            }
            p.pending = false;
            p.haveFrame = false;
        }

        // GL thread: (re)create textures to match the wanted layout.
        private void setupTextures() {
            if (!ready) {
                return;
            }
            boolean sizeChanged = streamW != texW || partH != texH;
            for (int i = 0; i < MAX_PARTS; i++) {
                final int index = i;
                Part p = glParts[i];
                if (i >= wantParts) {
                    releasePart(p);
                    continue;
                }
                if (p.tex != null && !sizeChanged) {
                    continue;
                }
                releasePart(p);
                int[] id = new int[1];
                GLES20.glGenTextures(1, id, 0);
                p.texId = id[0];
                GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, p.texId);
                GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES,
                        GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_LINEAR);
                GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES,
                        GLES20.GL_TEXTURE_MAG_FILTER, GLES20.GL_LINEAR);
                GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES,
                        GLES20.GL_TEXTURE_WRAP_S, GLES20.GL_CLAMP_TO_EDGE);
                GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES,
                        GLES20.GL_TEXTURE_WRAP_T, GLES20.GL_CLAMP_TO_EDGE);
                p.tex = new SurfaceTexture(p.texId);
                p.tex.setOnFrameAvailableListener(this);
                p.surface = new Surface(p.tex);
                main.post(new Runnable() {
                    @Override
                    public void run() {
                        attach(index, glParts[index].surface);
                    }
                });
            }
            texW = streamW;
            texH = partH;
        }

        @Override
        public void onSurfaceCreated(GL10 unused, EGLConfig config) {
            // Fresh GL context: texture names and SurfaceTextures from the
            // previous context are dead.
            for (int i = 0; i < MAX_PARTS; i++) {
                glParts[i].tex = null;
                glParts[i].surface = null;
                glParts[i].texId = 0;
                glParts[i].pending = false;
                glParts[i].haveFrame = false;
            }
            texW = -1;
            texH = -1;
            GLES20.glClearColor(0f, 0f, 0f, 1f);
            program = buildProgram();
            aPos = GLES20.glGetAttribLocation(program, "aPos");
            aTex = GLES20.glGetAttribLocation(program, "aTex");
            uTexMatrix = GLES20.glGetUniformLocation(program, "uTexMatrix");
            ready = program != 0;
            setupTextures();
        }

        @Override
        public void onSurfaceChanged(GL10 unused, int width, int height) {
            viewW = width;
            viewH = height;
        }

        @Override
        public void onDrawFrame(GL10 unused) {
            if (!ready) {
                GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT);
                return;
            }
            int count = wantParts;

            // The two decoders finish a few milliseconds apart. Presenting as
            // soon as one half is ready showed one half of frame N and the
            // other of N-1: the seam. Wait for both, with a cap so a wedged
            // half cannot freeze the picture (the watchdog restarts it).
            //
            // While waiting, the previous complete frame is drawn again.
            // Returning early instead would still swap buffers after the
            // clear, i.e. flash black a few times a second.
            boolean anyPending = false;
            boolean allPending = true;
            boolean allLive = true;
            for (int i = 0; i < count; i++) {
                Part p = glParts[i];
                if (p.tex == null || !p.haveFrame) {
                    allLive = false;
                }
                if (p.pending) {
                    anyPending = true;
                } else {
                    allPending = false;
                }
            }
            long now = System.currentTimeMillis();
            boolean canUpdate = true;
            if (anyPending && !allPending) {
                if (allLive) {
                    if (waitSince == 0) {
                        waitSince = now;
                        canUpdate = false;
                        if (!retryPosted) {
                            retryPosted = true;
                            main.postDelayed(new Runnable() {
                                @Override
                                public void run() {
                                    retryPosted = false;
                                    gl.requestRender();
                                }
                            }, 120);
                        }
                    } else if (now - waitSince < 150) {
                        canUpdate = false;
                    }
                }
                if (canUpdate) {
                    mixedPresents++;
                }
            }
            if (canUpdate) {
                waitSince = 0;
            }

            GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT);
            GLES20.glUseProgram(program);
            GLES20.glEnableVertexAttribArray(aPos);
            GLES20.glEnableVertexAttribArray(aTex);

            int band = viewH / count;
            boolean again = false;
            for (int i = 0; i < count; i++) {
                Part p = glParts[i];
                if (p.tex == null) {
                    continue;
                }
                if (p.pending && canUpdate) {
                    p.pending = false;
                    p.tex.updateTexImage();
                    p.tex.getTransformMatrix(p.matrix);
                    p.haveFrame = true;
                }
                if (!p.haveFrame) {
                    continue;
                }
                int top = i * band;
                int bottom = (i == count - 1) ? viewH : top + band;
                GLES20.glViewport(0, viewH - bottom, viewW, bottom - top);
                GLES20.glActiveTexture(GLES20.GL_TEXTURE0);
                GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, p.texId);
                GLES20.glUniformMatrix4fv(uTexMatrix, 1, false, p.matrix, 0);
                quad.position(0);
                GLES20.glVertexAttribPointer(aPos, 2, GLES20.GL_FLOAT, false, 16, quad);
                quad.position(2);
                GLES20.glVertexAttribPointer(aTex, 2, GLES20.GL_FLOAT, false, 16, quad);
                GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4);
                if (p.pending) {
                    again = true;
                }
            }
            GLES20.glDisableVertexAttribArray(aPos);
            GLES20.glDisableVertexAttribArray(aTex);
            if (again) {
                gl.requestRender();
            }
        }

        @Override
        public void onFrameAvailable(SurfaceTexture st) {
            for (int i = 0; i < MAX_PARTS; i++) {
                Part p = glParts[i];
                if (p.tex == st) {
                    p.pending = true;
                    gl.requestRender();
                    return;
                }
            }
        }

        private int buildProgram() {
            int vs = compile(GLES20.GL_VERTEX_SHADER,
                    "attribute vec4 aPos;\n"
                            + "attribute vec2 aTex;\n"
                            + "uniform mat4 uTexMatrix;\n"
                            + "varying vec2 vTex;\n"
                            + "void main() {\n"
                            + "  gl_Position = aPos;\n"
                            + "  vTex = (uTexMatrix * vec4(aTex, 0.0, 1.0)).xy;\n"
                            + "}");
            int fs = compile(GLES20.GL_FRAGMENT_SHADER,
                    "#extension GL_OES_EGL_image_external : require\n"
                            + "precision mediump float;\n"
                            + "uniform samplerExternalOES uTex;\n"
                            + "varying vec2 vTex;\n"
                            + "void main() { gl_FragColor = texture2D(uTex, vTex); }");
            int prog = GLES20.glCreateProgram();
            GLES20.glAttachShader(prog, vs);
            GLES20.glAttachShader(prog, fs);
            GLES20.glLinkProgram(prog);
            int[] ok = new int[1];
            GLES20.glGetProgramiv(prog, GLES20.GL_LINK_STATUS, ok, 0);
            if (ok[0] == 0) {
                Log.e(TAG, "GL program baglanamadi: " + GLES20.glGetProgramInfoLog(prog));
                GLES20.glDeleteProgram(prog);
                return 0;
            }
            return prog;
        }

        private int compile(int type, String source) {
            int shader = GLES20.glCreateShader(type);
            GLES20.glShaderSource(shader, source);
            GLES20.glCompileShader(shader);
            int[] ok = new int[1];
            GLES20.glGetShaderiv(shader, GLES20.GL_COMPILE_STATUS, ok, 0);
            if (ok[0] == 0) {
                Log.e(TAG, "GL shader derlenemedi: " + GLES20.glGetShaderInfoLog(shader));
            }
            return shader;
        }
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
        paused = true;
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
        renderer.releaseAll();
        gl.onPause();
        super.onPause();
    }

    @Override
    protected void onResume() {
        super.onResume();
        paused = false;
        // Recreates the GL surface; onSurfaceCreated hands fresh textures to
        // attach(), which reconnects the stream.
        gl.onResume();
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
