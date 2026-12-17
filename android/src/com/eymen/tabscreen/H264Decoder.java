package com.eymen.tabscreen;

import android.media.MediaCodec;
import android.media.MediaFormat;
import android.util.Log;
import android.view.Surface;

import java.nio.ByteBuffer;
import java.util.ArrayDeque;
import java.util.Iterator;

/**
 * Hardware H.264 decoder wired straight to a SurfaceView.
 *
 * The device (MT6580, Android 8.1) has no WebCodecs, so this replaces the whole
 * browser path: MediaCodec decodes, the surface compositor displays.
 *
 * Two hard rules for this vendor codec:
 *  - the synchronous MediaCodec API only: the async callbacks error out with
 *    0x80001001 right after start;
 *  - the codec is created, used and released on one worker thread only. Calling
 *    stop()/release() from another thread while dequeueInputBuffer() is running
 *    throws IllegalStateException and can crash omx@1.0-service with SIGSEGV,
 *    so reset() and release() only post a request and the worker does the work.
 *
 * Latency policy: at most one frame queued, oldest delta frame dropped.
 */
final class H264Decoder {
    private static final String TAG = "tabscreen.dec";
    private static final String MIME = "video/avc";
    private static final int MAX_QUEUE = 1;

    private static final class Frame {
        final byte[] data;
        final int off;
        final int len;
        final boolean key;

        Frame(byte[] data, int off, int len, boolean key) {
            this.data = data;
            this.off = off;
            this.len = len;
            this.key = key;
        }
    }

    private final Object lock = new Object();
    private final ArrayDeque<Frame> queue = new ArrayDeque<>();
    private final MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();

    // Only the worker thread touches these.
    private MediaCodec codec;
    private Surface surface;
    private int width;
    private int height;

    // Guarded by lock.
    private Surface wantSurface;
    private int wantWidth;
    private int wantHeight;
    private boolean needReset;
    private Thread worker;
    private boolean running;

    private long dropped;
    private long decoded;
    private long received;

    void reset(Surface s, int w, int h) {
        synchronized (lock) {
            wantSurface = s;
            wantWidth = w;
            wantHeight = h;
            needReset = true;
            if (worker == null) {
                running = true;
                worker = new Thread(new Runnable() {
                    @Override
                    public void run() {
                        decodeLoop();
                    }
                }, "h264-decoder");
                worker.setPriority(Thread.MAX_PRIORITY);
                worker.start();
            }
            lock.notifyAll();
        }
    }

    long decodedCount() {
        synchronized (lock) {
            return decoded;
        }
    }

    long droppedCount() {
        synchronized (lock) {
            return dropped;
        }
    }

    long receivedCount() {
        synchronized (lock) {
            return received;
        }
    }

    void push(byte[] data, int off, int len, boolean key) {
        // Own copy outside the lock: the reader reuses its receive buffer for
        // the next packet, and the copy is the slow part (~100 KB memcpy), so
        // holding the lock for it would stall the watchdog and other callers.
        byte[] copy = new byte[len];
        System.arraycopy(data, off, copy, 0, len);
        synchronized (lock) {
            received++;
            if (wantSurface == null) {
                return;
            }
            if (codec == null && !key) {
                return; // cannot start mid-GOP
            }
            while (queue.size() >= MAX_QUEUE) {
                boolean removed = false;
                Iterator<Frame> it = queue.iterator();
                while (it.hasNext()) {
                    if (!it.next().key) {
                        it.remove();
                        dropped++;
                        removed = true;
                        break;
                    }
                }
                if (!removed) {
                    break;
                }
            }
            queue.addLast(new Frame(copy, 0, len, key));
            lock.notifyAll();
        }
    }

    void release() {
        Thread t;
        synchronized (lock) {
            running = false;
            needReset = false;
            wantSurface = null;
            queue.clear();
            t = worker;
            worker = null;
            lock.notifyAll();
        }
        if (t != null) {
            try {
                t.join(1000);
            } catch (InterruptedException ignored) {
            }
        }
    }

    // ------------------------------------------------------------ worker ----

    private void decodeLoop() {
        try {
            while (true) {
                MediaCodec c;
                Frame frame;
                synchronized (lock) {
                    if (!running) {
                        return;
                    }
                    if (needReset) {
                        closeCodec();
                        surface = wantSurface;
                        width = wantWidth;
                        height = wantHeight;
                        needReset = false;
                        queue.clear();
                    }
                    if (codec == null && !queue.isEmpty() && queue.peekFirst().key) {
                        Frame first = queue.peekFirst();
                        byte[] sps = findNal(first.data, first.off, first.len, 7);
                        byte[] pps = findNal(first.data, first.off, first.len, 8);
                        if (sps != null && pps != null) {
                            startCodec(sps, pps);
                        } else {
                            queue.pollFirst(); // unusable fragment
                        }
                    }
                    c = codec;
                    frame = queue.pollFirst();
                }

                if (c == null) {
                    sleep(20);
                    continue;
                }

                boolean did = false;
                if (frame != null) {
                    try {
                        int index = c.dequeueInputBuffer(2000);
                        if (index >= 0) {
                            ByteBuffer buffer = c.getInputBuffer(index);
                            if (buffer != null) {
                                if (buffer.capacity() < frame.len) {
                                    Log.e(TAG, "girdi tamponu kucuk: cap=" + buffer.capacity()
                                            + " len=" + frame.len);
                                    c.queueInputBuffer(index, 0, 0, 0, 0);
                                } else {
                                    buffer.clear();
                                    buffer.put(frame.data, frame.off, frame.len);
                                    c.queueInputBuffer(index, 0, frame.len,
                                            System.nanoTime() / 1000, 0);
                                }
                                did = true;
                            }
                        } else {
                            // No input buffer this round: put the frame back at the front.
                            synchronized (lock) {
                                if (codec == c) {
                                    queue.addFirst(frame);
                                }
                            }
                        }
                    } catch (Exception e) {
                        fail("girdi", e);
                        continue;
                    }
                }

                try {
                    int out = c.dequeueOutputBuffer(info, 0);
                    if (out >= 0) {
                        boolean config = (info.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) != 0;
                        c.releaseOutputBuffer(out, !config);
                        if (!config) {
                            synchronized (lock) {
                                decoded++;
                            }
                        }
                        did = true;
                    } else if (out == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                        Log.i(TAG, "cikti formati: " + c.getOutputFormat());
                    } else if (out == MediaCodec.INFO_OUTPUT_BUFFERS_CHANGED) {
                        did = true;
                    }
                } catch (Exception e) {
                    fail("cikti", e);
                    continue;
                }

                if (!did) {
                    sleep(2);
                }
            }
        } finally {
            synchronized (lock) {
                closeCodec();
                if (!running) {
                    worker = null;
                }
            }
        }
    }

    /** Called on the worker thread only, with the lock held. */
    private void fail(String where, Exception e) {
        Log.e(TAG, where + " hatasi: " + e);
        closeCodec();
        queue.clear();
    }

    private static void sleep(long ms) {
        try {
            Thread.sleep(ms);
        } catch (InterruptedException ignored) {
        }
    }

    // ------------------------------------------------------------ codec ----

    /** Worker thread only. */
    private void startCodec(byte[] sps, byte[] pps) {
        try {
            MediaFormat format = MediaFormat.createVideoFormat(MIME, width, height);
            format.setByteBuffer("csd-0", ByteBuffer.wrap(sps));
            format.setByteBuffer("csd-1", ByteBuffer.wrap(pps));
            format.setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, 512 * 1024);

            MediaCodec c = MediaCodec.createDecoderByType(MIME);
            c.configure(format, surface, null, 0);
            c.start();
            codec = c;
            Log.i(TAG, "decoder basladi " + width + "x" + height);
        } catch (Exception e) {
            codec = null;
            Log.e(TAG, "decoder acilamadi: " + e);
        }
    }

    /** Worker thread only. */
    private void closeCodec() {
        MediaCodec c = codec;
        codec = null;
        if (c == null) {
            return;
        }
        try {
            c.stop();
        } catch (Exception ignored) {
        }
        try {
            c.release();
        } catch (Exception ignored) {
        }
    }

    // -------------------------------------------------------------- bits ----

    /** Copies one NAL unit of the given type, with its start code. */
    private static byte[] findNal(byte[] data, int off, int len, int wanted) {
        int end = off + len;
        int start = -1;
        int i = off;
        while (i + 3 < end) {
            if (data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1) {
                if (start >= 0) {
                    return slice(data, start, i);
                }
                if ((data[i + 3] & 0x1f) == wanted) {
                    // Keep the full 4-byte start code when the source has one.
                    start = (i > off && data[i - 1] == 0) ? i - 1 : i;
                }
                i += 3;
            } else {
                i++;
            }
        }
        if (start >= 0) {
            return slice(data, start, end);
        }
        return null;
    }

    private static byte[] slice(byte[] data, int from, int to) {
        byte[] out = new byte[to - from];
        System.arraycopy(data, from, out, 0, out.length);
        return out;
    }
}
