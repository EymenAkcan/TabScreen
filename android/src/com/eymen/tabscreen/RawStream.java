package com.eymen.tabscreen;

import android.util.Log;

import org.json.JSONObject;

import java.io.BufferedInputStream;
import java.io.DataInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.net.Socket;

/**
 * TCP client for the server's /raw endpoint.
 *
 * Packet layout: [u8 type][u32 length LE][payload]
 * type 1 = cfg JSON, type 2 = [u8 key][u8 part][annex-b access unit].
 */
final class RawStream implements Runnable {
    private static final String TAG = "tabscreen.raw";

    interface Listener {
        void onConfig(int w, int h, int fps, int parts, int partH);

        void onFrame(byte[] data, int off, int len, boolean key, int part);

        /** `self` lets the activity ignore a stale stream that is closing late. */
        void onClosed(RawStream self, String reason);
    }

    private final String host;
    private final int port;
    private final Listener listener;
    private final Object writeLock = new Object();
    private final Object outLock = new Object();
    private final java.util.ArrayDeque<Line> outbox = new java.util.ArrayDeque<>();
    /** Last sequence number seen per slice, to notice frames the socket lost. */
    private final int[] lastSeq = new int[8];
    private final boolean[] haveSeq = new boolean[8];
    private long lastKeyAsk;

    private volatile Socket socket;
    private volatile OutputStream out;
    private volatile boolean running = true;

    /**
     * One queued input line. Touch moves are coalescable: only the newest
     * position of a contact matters, while down/up must always reach the PC
     * (dropping them leaves a button stuck down).
     */
    private static final class Line {
        final String text;
        final int moveSlot; // -1 = deliver, 0/1 = "move" of that contact

        Line(String text, int moveSlot) {
            this.text = text;
            this.moveSlot = moveSlot;
        }
    }

    RawStream(String host, int port, Listener listener) {
        this.host = host;
        this.port = port;
        this.listener = listener;
    }

    void start() {
        Thread thread = new Thread(this, "raw-stream");
        thread.setPriority(Thread.MAX_PRIORITY);
        thread.start();
    }

    void stop() {
        running = false;
        synchronized (outLock) {
            outLock.notifyAll();
        }
        Socket s = socket;
        if (s != null) {
            try {
                s.close();
            } catch (IOException ignored) {
            }
        }
    }

    /**
     * Queues one JSON command line. Writing happens on the stream thread: the UI
     * thread is not allowed to touch a socket on Android.
     */
    void send(String json) {
        enqueue(new Line(json, -1));
    }

    /**
     * Queues a touch move. Older pending moves of the same contact are dropped,
     * so a slow socket never turns into a growing backlog of stale positions.
     */
    void sendMove(int slot, String json) {
        synchronized (outLock) {
            if (!running) {
                return;
            }
            java.util.Iterator<Line> it = outbox.iterator();
            while (it.hasNext()) {
                if (it.next().moveSlot == slot) {
                    it.remove();
                }
            }
            outbox.addLast(new Line(json, slot));
            outLock.notifyAll();
        }
    }

    private void enqueue(Line line) {
        synchronized (outLock) {
            if (!running) {
                return;
            }
            // Moves are coalesced, so the queue only grows when the socket is
            // dead; stop piling up then.
            if (outbox.size() > 4096) {
                return;
            }
            outbox.addLast(line);
            outLock.notifyAll();
        }
    }

    /**
     * The video stream and the input stream share one socket. When the Wi-Fi
     * link stalls for a moment, the backlog is drained in a single write instead
     * of one packet per line, and down/up events are never thrown away.
     */
    private void writerLoop() {
        StringBuilder batch = new StringBuilder(512);
        byte[] bytes;
        while (running) {
            synchronized (outLock) {
                while (running && outbox.isEmpty()) {
                    try {
                        outLock.wait(250);
                    } catch (InterruptedException e) {
                        return;
                    }
                }
                if (!running) {
                    return;
                }
                batch.setLength(0);
                while (!outbox.isEmpty()) {
                    batch.append(outbox.pollFirst().text).append('\n');
                }
            }
            OutputStream o = out;
            if (o == null) {
                return;
            }
            try {
                bytes = batch.toString().getBytes("UTF-8");
            } catch (java.io.UnsupportedEncodingException e) {
                return;
            }
            synchronized (writeLock) {
                try {
                    o.write(bytes);
                    o.flush();
                } catch (IOException e) {
                    return;
                }
            }
        }
    }

    /**
     * Per-slice sequence check: a gap means the server dropped a frame on the
     * way here, so the picture stays corrupt until the next IDR. Ask for one
     * right away instead of waiting for the stall watchdog.
     */
    private void noteSeq(int part, int seq, boolean key) {
        if (part < 0 || part >= lastSeq.length) {
            return;
        }
        boolean gap = haveSeq[part] && !key && seq != lastSeq[part] + 1;
        lastSeq[part] = seq;
        haveSeq[part] = true;
        if (!gap) {
            return;
        }
        long now = System.currentTimeMillis();
        if (now - lastKeyAsk >= 600) {
            lastKeyAsk = now;
            send("{\"t\":\"key\"}");
        }
    }

    @Override
    public void run() {
        String reason = "kapandi";
        try {
            Socket s = new Socket();
            s.setTcpNoDelay(true);
            s.setReceiveBufferSize(256 * 1024);
            s.connect(new InetSocketAddress(host, port), 5000);
            socket = s;
            out = s.getOutputStream();
            out.write(("GET /raw HTTP/1.1\r\nHost: " + host + "\r\n\r\n").getBytes("UTF-8"));
            out.flush();

            DataInputStream in = new DataInputStream(
                    new BufferedInputStream(s.getInputStream(), 128 * 1024));
            readHttpHead(in);
            Log.i(TAG, "baglandi " + host + ":" + port);

            Thread writer = new Thread(new Runnable() {
                @Override
                public void run() {
                    writerLoop();
                }
            }, "raw-writer");
            writer.start();

            byte[] head = new byte[5];
            byte[] payload = new byte[64 * 1024];

            while (running) {
                in.readFully(head);
                int type = head[0] & 0xff;
                int len = (head[1] & 0xff)
                        | ((head[2] & 0xff) << 8)
                        | ((head[3] & 0xff) << 16)
                        | ((head[4] & 0xff) << 24);
                if (len < 0 || len > 8 * 1024 * 1024) {
                    throw new IOException("bozuk paket uzunlugu: " + len);
                }
                if (payload.length < len) {
                    payload = new byte[len + (len >> 1)];
                }
                in.readFully(payload, 0, len);

                if (type == 1) {
                    JSONObject cfg = new JSONObject(new String(payload, 0, len, "UTF-8"));
                    listener.onConfig(cfg.optInt("w", 1280), cfg.optInt("h", 720),
                            cfg.optInt("fps", 60), cfg.optInt("parts", 1),
                            cfg.optInt("partH", 720));
                } else if (type == 2 && len > 6) {
                    int part = payload[1] & 0xff;
                    boolean key = payload[0] == 1;
                    int seq = (payload[2] & 0xff)
                            | ((payload[3] & 0xff) << 8)
                            | ((payload[4] & 0xff) << 16)
                            | ((payload[5] & 0xff) << 24);
                    noteSeq(part, seq, key);
                    listener.onFrame(payload, 6, len - 6, key, part);
                }
            }
        } catch (Exception e) {
            reason = e.toString();
            if (running) {
                Log.w(TAG, "baglanti bitti: " + reason);
            }
        } finally {
            running = false;
            Socket s = socket;
            if (s != null) {
                try {
                    s.close();
                } catch (IOException ignored) {
                }
            }
            socket = null;
            out = null;
            listener.onClosed(this, reason);
        }
    }

    private static void readHttpHead(InputStream in) throws IOException {
        int matched = 0;
        while (matched < 4) {
            int b = in.read();
            if (b < 0) {
                throw new IOException("sunucu kapatti");
            }
            if ((matched == 0 || matched == 2) && b == '\r') {
                matched++;
            } else if ((matched == 1 || matched == 3) && b == '\n') {
                matched++;
            } else {
                matched = b == '\r' ? 1 : 0;
            }
        }
    }
}
