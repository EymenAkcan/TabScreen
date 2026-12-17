package com.eymen.tabscreen;

import android.app.Activity;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.Bundle;
import android.text.InputType;
import android.view.Gravity;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

public class MainActivity extends Activity {
    private EditText ip;
    private EditText width;
    private EditText height;
    private EditText fps;
    private EditText bitrate;
    private EditText port;
    private CheckBox touch;
    private TextView status;
    private LinearLayout foundList;
    private SharedPreferences prefs;
    private boolean autoPending;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        prefs = getSharedPreferences("tabscreen", MODE_PRIVATE);

        ScrollView scroll = new ScrollView(this);
        scroll.setBackgroundColor(0xFF07080A);

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        int pad = dp(28);
        root.setPadding(pad, pad, pad, pad);
        scroll.addView(root, new ScrollView.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        TextView title = new TextView(this);
        title.setText("TabScreen");
        title.setTextSize(30);
        title.setTextColor(0xFFFFFFFF);
        root.addView(title);

        TextView version = new TextView(this);
        version.setText("v" + versionName());
        version.setTextColor(0xFF7A7F88);
        version.setTextSize(13);
        root.addView(version);

        TextView sub = new TextView(this);
        sub.setText("PC'de ikinci ekran olarak calisir. PC'de TabScreen.exe calissin. "
                + "Bulunan PC'ler asagida listelenir; baglanmak icin uzerine dokun. "
                + "Once ayarlari yapip sonra Baglan'a da basabilirsin.");
        sub.setTextColor(0xFF8B8F98);
        sub.setTextSize(14);
        sub.setPadding(0, dp(8), 0, dp(16));
        root.addView(sub);

        // Found PCs appear here; touching one connects. Nothing connects by
        // itself, so the settings below stay reachable.
        foundList = new LinearLayout(this);
        foundList.setOrientation(LinearLayout.VERTICAL);
        foundList.setPadding(0, 0, 0, dp(8));
        root.addView(foundList);

        LinearLayout ipRow = new LinearLayout(this);
        ipRow.setOrientation(LinearLayout.HORIZONTAL);
        ipRow.setGravity(Gravity.CENTER_VERTICAL);

        ip = new EditText(this);
        ip.setText(prefs.getString("ip", "192.168.1.100"));
        ip.setInputType(InputType.TYPE_CLASS_TEXT);
        ip.setSingleLine(true);
        ip.setTextColor(0xFFFFFFFF);
        ip.setTextSize(18);
        ip.setHint("PC IP");
        LinearLayout.LayoutParams ipLp = new LinearLayout.LayoutParams(0,
                ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
        ipRow.addView(ip, ipLp);

        Button find = new Button(this);
        find.setText("Bul");
        find.setOnClickListener(new android.view.View.OnClickListener() {
            @Override
            public void onClick(android.view.View v) {
                discover();
            }
        });
        ipRow.addView(find);
        root.addView(labelled("PC IP adresi", ipRow));

        LinearLayout numbers = new LinearLayout(this);
        numbers.setOrientation(LinearLayout.HORIZONTAL);
        numbers.setPadding(0, dp(16), 0, dp(8));

        width = number("Genislik", prefs.getInt("w", 1280), numbers);
        height = number("Yukseklik", prefs.getInt("h", 800), numbers);
        fps = number("FPS", prefs.getInt("fps", 30), numbers);
        port = number("Port", prefs.getInt("port", 8099), numbers);
        root.addView(numbers);

        LinearLayout numbers2 = new LinearLayout(this);
        numbers2.setOrientation(LinearLayout.HORIZONTAL);
        bitrate = number("Mbit/s", prefs.getInt("mbit", 16), numbers2);
        root.addView(numbers2);

        CheckBox touchBox = new CheckBox(this);
        touchBox.setText("Dokunmatik ekrani PC'ye bagla (gercek dokunmatik)");
        touchBox.setChecked(prefs.getBoolean("touch", true));
        touchBox.setTextColor(0xFFB6F7C1);
        touchBox.setTextSize(14);
        touchBox.setPadding(0, dp(12), 0, 0);
        root.addView(touchBox);
        touch = touchBox;

        TextView note = new TextView(this);
        note.setText("Varsayilan 1280x800 @ 30 fps: tam panel, iki dilim. "
                + "Yukseklik 720 = tek codec, en akici; 800 = iki 1280x400 dilim; "
                + "bazen takilma olabilir. "
                + "Dokunmatik varsayilan acik ve gercek parmak olarak gider: dokunma "
                + "PC imlecini suruklemez. Klasik pencerelerde parmak basiliyken imlec "
                + "parmagin altina gelir, birakinca eski yerine doner.");
        note.setTextColor(0xFF7A7F88);
        note.setTextSize(12);
        note.setPadding(0, dp(10), 0, dp(20));
        root.addView(note);

        Button connect = new Button(this);
        connect.setText("Baglan");
        connect.setTextSize(20);
        connect.setOnClickListener(new android.view.View.OnClickListener() {
            @Override
            public void onClick(android.view.View v) {
                connect();
            }
        });
        root.addView(connect, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(56)));

        status = new TextView(this);
        status.setTextColor(0xFFB6F7C1);
        status.setTextSize(14);
        status.setPadding(0, dp(18), 0, 0);
        root.addView(status);

        setContentView(scroll);

        // Do not pop the keyboard on launch: nothing needs typing yet.
        scroll.setFocusableInTouchMode(true);
        scroll.requestFocus();

        // Only list PCs at launch; connecting needs a deliberate touch. The one
        // exception is the PC asking for it over the cable (see handleAutoConnect).
        scan();
        handleAutoConnect(getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        // Replugging the cable reuses this activity (CLEAR_TOP|SINGLE_TOP).
        setIntent(intent);
        handleAutoConnect(intent);
    }

    /**
     * The PC launches this activity with `auto=true` when the USB cable is
     * attached. Then the stream opens straight away against the forwarded port;
     * this settings screen stays underneath, so one Back returns here.
     * Opening the app by hand carries no extra and still shows the list.
     */
    private void handleAutoConnect(Intent intent) {
        if (intent == null || !intent.getBooleanExtra("auto", false)) {
            return;
        }
        String host = intent.getStringExtra("ip");
        if (host == null || host.trim().isEmpty()) {
            host = ip.getText().toString().trim();
        }
        if (host.isEmpty()) {
            status.setText("PC IP yok: ayarlardan girip Baglan'a bas.");
            return;
        }
        ip.setText(host);
        status.setText("Baglaniyor: " + host);
        if (autoPending) {
            return;
        }
        autoPending = true;
        // Let onCreate finish (the views must exist before connect() reads them).
        new android.os.Handler(getMainLooper()).postDelayed(new Runnable() {
            @Override
            public void run() {
                autoPending = false;
                // Do not remember 127.0.0.1 as the preferred PC: the saved IP is
                // what the Wi-Fi path falls back to when the cable is unplugged.
                connect(false);
            }
        }, 300);
    }

    @Override
    protected void onResume() {
        super.onResume();
        // Coming back from the stream: the last status still says "Baglaniyor".
        if (foundList != null && foundList.getChildCount() > 0) {
            status.setText("Baglanmak icin yukaridaki PC'ye dokun.");
        }
    }

    private LinearLayout labelled(String text, android.view.View container) {
        TextView label = new TextView(this);
        label.setText(text);
        label.setTextColor(0xFFB6F7C1);
        label.setTextSize(13);
        label.setPadding(0, dp(12), 0, dp(4));
        LinearLayout wrap = new LinearLayout(this);
        wrap.setOrientation(LinearLayout.VERTICAL);
        wrap.addView(label);
        wrap.addView(container);
        return wrap;
    }

    private EditText number(String label, int value, LinearLayout row) {
        LinearLayout cell = new LinearLayout(this);
        cell.setOrientation(LinearLayout.VERTICAL);
        cell.setPadding(dp(4), 0, dp(12), 0);

        TextView text = new TextView(this);
        text.setText(label);
        text.setTextColor(0xFF8B8F98);
        text.setTextSize(12);
        cell.addView(text);

        EditText edit = new EditText(this);
        edit.setText(String.valueOf(value));
        edit.setInputType(InputType.TYPE_CLASS_NUMBER);
        edit.setSingleLine(true);
        edit.setTextColor(0xFFFFFFFF);
        edit.setTextSize(16);
        cell.addView(edit);

        row.addView(cell, new LinearLayout.LayoutParams(0,
                ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        return edit;
    }

    private void discover() {
        scan();
    }

    /**
     * Looks for PCs and lists them. Wi-Fi broadcast first, then localhost (USB
     * cable with `adb reverse`). Never connects on its own: the user touches a
     * row, or presses Baglan, so the settings remain usable.
     */
    private void scan() {
        status.setText("PC araniyor...");
        new Thread(new Runnable() {
            @Override
            public void run() {
                Discovery.Found found = Discovery.find(2500);
                final java.util.List<Discovery.Found> all =
                        new java.util.ArrayList<Discovery.Found>();
                if (found != null) {
                    all.add(found);
                }
                if (usbReachable() && (found == null || !"127.0.0.1".equals(found.ip))) {
                    all.add(new Discovery.Found("127.0.0.1", "USB (kablo)"));
                }
                runOnUiThread(new Runnable() {
                    @Override
                    public void run() {
                        foundList.removeAllViews();
                        if (all.isEmpty()) {
                            status.setText("PC bulunamadi. Ayni Wi-Fi aginda misin? "
                                    + "Kablo icin USB hata ayiklama acik olmali. "
                                    + "IP'yi elle girip Baglan'a bas.");
                            return;
                        }
                        for (Discovery.Found f : all) {
                            foundRow(f.ip, f.name + "\n" + f.ip + "  -  baglanmak icin dokun");
                        }
                        if (ip.getText().toString().trim().isEmpty()) {
                            ip.setText(all.get(0).ip);
                        }
                        status.setText("Baglanmak icin yukaridaki PC'ye dokun.");
                    }
                });
            }
        }).start();
    }

    /** One tappable PC entry in the found list. */
    private void foundRow(final String host, String label) {
        TextView row = new TextView(this);
        row.setText(label);
        row.setTextColor(0xFFFFFFFF);
        row.setTextSize(17);
        row.setPadding(dp(16), dp(12), dp(16), dp(12));
        row.setBackgroundColor(0xFF23272E);
        row.setClickable(true);
        row.setFocusable(true);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.bottomMargin = dp(8);
        row.setLayoutParams(lp);
        row.setOnClickListener(new android.view.View.OnClickListener() {
            @Override
            public void onClick(android.view.View v) {
                ip.setText(host);
                status.setText("Baglaniyor: " + host);
                connect();
            }
        });
        foundList.addView(row);
    }

    /** True when the PC port answers on localhost, i.e. `adb reverse` is active. */
    private boolean usbReachable() {
        int pt = Math.max(1, Math.min(65535, value(port, 8099)));
        java.net.Socket socket = new java.net.Socket();
        try {
            socket.connect(new java.net.InetSocketAddress("127.0.0.1", pt), 400);
            return true;
        } catch (Exception e) {
            return false;
        } finally {
            try {
                socket.close();
            } catch (Exception ignored) {
                // nothing to do
            }
        }
    }

    private void connect() {
        connect(true);
    }

    private void connect(boolean rememberHost) {
        String host = ip.getText().toString().trim();
        if (host.isEmpty()) {
            status.setText("PC IP gir.");
            return;
        }

        int w = value(width, 1280);
        int h = value(height, 800);
        int f = Math.max(10, Math.min(120, value(fps, 30)));
        int mb = Math.max(1, value(bitrate, 16));
        int pt = Math.max(1, Math.min(65535, value(port, 8099)));
        boolean wantsTouch = touch != null && touch.isChecked();

        w = Math.max(320, Math.min(1280, w)) & ~1;
        h = h <= 0 ? 0 : (Math.max(200, Math.min(800, h)) & ~1);
        // Above 720 lines the picture is split into two decoders sharing one VPU.
        // 30 fps is what both slices sustain together; asking for more made one
        // half of the picture lag behind the other. A single 720p slice holds
        // 40; 55 wedges the MTK decoder.
        if (h > 720 && f > 30) {
            f = 30;
            if (fps != null) {
                fps.setText("30");
            }
        } else if (h <= 720 && f > 40) {
            f = 40;
            if (fps != null) {
                fps.setText("40");
            }
        }

        android.content.SharedPreferences.Editor edit = prefs.edit()
                .putInt("w", w)
                .putInt("h", h)
                .putInt("fps", f)
                .putInt("mbit", mb)
                .putInt("port", pt)
                .putBoolean("touch", wantsTouch);
        if (rememberHost) {
            edit.putString("ip", host);
        }
        edit.apply();

        Intent intent = new Intent(this, DisplayActivity.class);
        intent.putExtra("ip", host);
        intent.putExtra("w", w);
        intent.putExtra("h", h);
        intent.putExtra("fps", f);
        intent.putExtra("bitrate", mb * 1_000_000);
        intent.putExtra("port", pt);
        intent.putExtra("touch", wantsTouch);
        startActivity(intent);
    }

    private int value(EditText field, int fallback) {
        try {
            return Integer.parseInt(field.getText().toString().trim());
        } catch (Exception e) {
            return fallback;
        }
    }

    private String versionName() {
        try {
            return getPackageManager().getPackageInfo(getPackageName(), 0).versionName;
        } catch (Exception e) {
            return "?";
        }
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }
}
