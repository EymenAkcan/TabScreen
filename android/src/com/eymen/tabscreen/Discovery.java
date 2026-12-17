package com.eymen.tabscreen;

import org.json.JSONObject;

import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.net.SocketTimeoutException;

/** Finds the PC by broadcasting to the server's UDP discovery port. */
final class Discovery {
    static final int PORT = 8100;

    /** A PC that answered the probe. */
    static final class Found {
        final String ip;
        final String name;

        Found(String ip, String name) {
            this.ip = ip;
            this.name = name;
        }
    }

    private Discovery() {}

    static Found find(int timeoutMs) {
        DatagramSocket socket = null;
        try {
            socket = new DatagramSocket();
            socket.setBroadcast(true);
            socket.setSoTimeout(250);

            byte[] probe = "TABSCREEN?".getBytes("UTF-8");
            byte[] buf = new byte[1024];
            long end = System.currentTimeMillis() + timeoutMs;

            while (System.currentTimeMillis() < end) {
                try {
                    socket.send(new DatagramPacket(
                            probe, probe.length,
                            InetAddress.getByName("255.255.255.255"), PORT));
                } catch (Exception ignored) {
                    // Wi-Fi may forbid broadcast; the retry loop just keeps going.
                }
                try {
                    DatagramPacket packet = new DatagramPacket(buf, buf.length);
                    socket.receive(packet);
                    String text = new String(buf, 0, packet.getLength(), "UTF-8");
                    if (text.contains("\"t\":\"tabscreen\"")) {
                        JSONObject obj = new JSONObject(text);
                        String ip = obj.optString("ip", "");
                        if (ip.isEmpty()) {
                            ip = packet.getAddress().getHostAddress();
                        }
                        String name = obj.optString("name", "");
                        if (name.isEmpty()) {
                            name = "PC";
                        }
                        return new Found(ip, name);
                    }
                } catch (SocketTimeoutException ignored) {
                    // try again
                }
            }
        } catch (Exception ignored) {
            // fall through, manual IP entry still works
        } finally {
            if (socket != null) {
                socket.close();
            }
        }
        return null;
    }
}
