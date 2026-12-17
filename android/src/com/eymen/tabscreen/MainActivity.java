package com.eymen.tabscreen;

import android.app.Activity;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.res.ColorStateList;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.text.InputType;
import android.util.DisplayMetrics;
import android.view.Gravity;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.TextView;

public class MainActivity extends Activity {
    private static final int BG = 0xFF07080A;
    private static final int CARD = 0xFF12161C;
    private static final int FIELD = 0xFF1A2028;
    private static final int ACCENT = 0xFF3DDC84;
    private static final int TEXT = 0xFFECEFF3;
    private static final int MUTED = 0xFF8B93A1;

    private EditText ip;
    private EditText width;
    private EditText height;
    private EditText fps;
    private EditText port;
    private SeekBar bitrate;
    private TextView bitrateLabel;
    private CheckBox touch;
    private TextView status;
    private LinearLayout foundList;
    private SharedPreferences prefs;
    private boolean autoPending;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        prefs = getSharedPreferences("tabscreen", MODE_PRIVATE);
        Strings.en = prefs.getBoolean("en", true);

        ScrollView scroll = new ScrollView(this);
        scroll.setBackgroundColor(BG);

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        int pad = dp(24);
        root.setPadding(pad, pad, pad, pad);
        scroll.addView(root, new ScrollView.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        LinearLayout titleRow = new LinearLayout(this);
        titleRow.setOrientation(LinearLayout.HORIZONTAL);
        titleRow.setGravity(Gravity.CENTER_VERTICAL);

        TextView title = new TextView(this);
        title.setText("TabScreen");
        title.setTextSize(30);
        title.setTextColor(TEXT);
        titleRow.addView(title, new LinearLayout.LayoutParams(0,
                ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        Button lang = new Button(this);
        lang.setText(Strings.en ? "Turkce" : "English");
        lang.setTextSize(13);
        tint(lang, CARD, TEXT);
        lang.setOnClickListener(new android.view.View.OnClickListener() {
            @Override
            public void onClick(android.view.View v) {
                prefs.edit().putBoolean("en", !Strings.en).apply();
                recreate();
            }
        });
        titleRow.addView(lang);
        root.addView(titleRow);

        TextView version = new TextView(this);
        version.setText("v" + versionName());
        version.setTextColor(MUTED);
        version.setTextSize(13);
        root.addView(version);

        TextView sub = new TextView(this);
        sub.setText(Strings.t(
                "PC'de ikinci ekran olarak calisir. PC'de tabscreen.exe calissin. "
                        + "Bulunan PC'ler asagida listelenir; baglanmak icin uzerine dokun.",
                "Works as a second screen for your PC. Run tabscreen.exe on the PC. "
                        + "Found PCs are listed below; tap one to connect."));
        sub.setTextColor(MUTED);
        sub.setTextSize(14);
        sub.setPadding(0, dp(8), 0, dp(16));
        root.addView(sub);

        // Found PCs appear here; touching one connects. Nothing connects by
        // itself, so the settings below stay reachable.
        foundList = new LinearLayout(this);
        foundList.setOrientation(LinearLayout.VERTICAL);
        foundList.setPadding(0, 0, 0, dp(8));
        root.addView(foundList);

        root.addView(section(Strings.t("Baglanti", "Connection")));

        LinearLayout ipRow = new LinearLayout(this);
        ipRow.setOrientation(LinearLayout.HORIZONTAL);
        ipRow.setGravity(Gravity.CENTER_VERTICAL);

        ip = new EditText(this);
        ip.setText(prefs.getString("ip", "192.168.1.100"));
        ip.setInputType(InputType.TYPE_CLASS_TEXT);
        ip.setSingleLine(true);
        ip.setHint("192.168.1.x");
        style(ip, 18);
        LinearLayout.LayoutParams ipLp = new LinearLayout.LayoutParams(0,
                ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
        ipRow.addView(ip, ipLp);

        Button find = new Button(this);
        find.setText(Strings.t("Bul", "Find"));
        tint(find, ACCENT, 0xFF06210F);
        find.setOnClickListener(new android.view.View.OnClickListener() {
            @Override
            public void onClick(android.view.View v) {
                scan();
            }
        });
        ipRow.addView(find);
        root.addView(labelled(Strings.t("PC IP adresi", "PC IP address"), ipRow));

        root.addView(section(Strings.t("Akis ayarlari", "Stream settings")));

        LinearLayout numbers = new LinearLayout(this);
        numbers.setOrientation(LinearLayout.HORIZONTAL);
        numbers.setPadding(0, dp(8), 0, dp(4));

        DisplayMetrics dm = getResources().getDisplayMetrics();
        int panelW = Math.min(1280, dm.widthPixels) & ~1;
        int panelH = Math.min(800, dm.heightPixels) & ~1;

        width = number(Strings.t("Genislik", "Width"), prefs.getInt("w", panelW), numbers);
        height = number(Strings.t("Yukseklik", "Height"), prefs.getInt("h", panelH), numbers);
        fps = number("FPS", prefs.getInt("fps", panelH > 720 ? 30 : 40), numbers);
        port = number("Port", prefs.getInt("port", 8099), numbers);
        root.addView(numbers);

        LinearLayout bitrateRow = new LinearLayout(this);
        bitrateRow.setOrientation(LinearLayout.HORIZONTAL);
        bitrateRow.setGravity(Gravity.CENTER_VERTICAL);
        bitrateRow.setPadding(0, dp(8), 0, 0);

        bitrateLabel = new TextView(this);
        bitrateLabel.setTextColor(TEXT);
        bitrateLabel.setTextSize(15);
        bitrateLabel.setMinWidth(dp(90));
        bitrate = new SeekBar(this);
        bitrate.setMax(28); // 2..30 Mbit/s
        bitrate.setProgress(prefs.getInt("mbit", 16) - 2);
        updateBitrateLabel();
        bitrate.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override
            public void onProgressChanged(SeekBar seekBar, int progress, boolean fromUser) {
                updateBitrateLabel();
            }

            @Override
            public void onStartTrackingTouch(SeekBar seekBar) {
            }

            @Override
            public void onStopTrackingTouch(SeekBar seekBar) {
            }
        });
        bitrateRow.addView(bitrateLabel);
        bitrateRow.addView(bitrate, new LinearLayout.LayoutParams(0,
                ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        root.addView(bitrateRow);

        Button auto = new Button(this);
        auto.setText(Strings.t("Cihaza gore ayarla", "Match this device"));
        auto.setTextSize(13);
        tint(auto, CARD, TEXT);
        auto.setOnClickListener(new android.view.View.OnClickListener() {
            @Override
            public void onClick(android.view.View v) {
                matchDevice();
            }
        });
        root.addView(auto);

        CheckBox touchBox = new CheckBox(this);
        touchBox.setText(Strings.t(
                "Dokunmatik ekrani PC'ye bagla (gercek dokunmatik)",
                "Forward tablet touch to the PC (real touch)"));
        touchBox.setChecked(prefs.getBoolean("touch", true));
        touchBox.setTextColor(ACCENT);
        touchBox.setTextSize(14);
        touchBox.setPadding(0, dp(12), 0, 0);
        root.addView(touchBox);
        touch = touchBox;

        TextView note = new TextView(this);
        note.setText(Strings.t(
                "Varsayilan tam panel: iki dilim, 30 fps. Yukseklik 720 = tek codec, "
                        + "en akici. Dokunmatik acikken parmak PC'ye gercek parmak olarak gider; "
                        + "PC imleci parmagi takip etmez.",
                "Default is the full panel: two slices at 30 fps. Height 720 = single "
                        + "codec, smoothest. With touch on, your finger reaches the PC as a "
                        + "real finger; the PC cursor does not follow it."));
        note.setTextColor(MUTED);
        note.setTextSize(12);
        note.setPadding(0, dp(10), 0, dp(20));
        root.addView(note);

        Button connect = new Button(this);
        connect.setText(Strings.t("Baglan", "Connect"));
        connect.setTextSize(20);
        tint(connect, ACCENT, 0xFF06210F);
        connect.setOnClickListener(new android.view.View.OnClickListener() {
            @Override
            public void onClick(android.view.View v) {
                connect();
            }
        });
        root.addView(connect, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(56)));

        status = new TextView(this);
        status.setTextColor(ACCENT);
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
            status.setText(Strings.t("PC IP yok: ayarlardan girip Baglan'a bas.",
                    "No PC IP: enter it in settings and press Connect."));
            return;
        }
        ip.setText(host);
        status.setText(Strings.t("Baglaniyor: ", "Connecting: ") + host);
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
        // Coming back from the stream: the last status still says "Connecting".
        if (foundList != null && foundList.getChildCount() > 0) {
            status.setText(Strings.t("Baglanmak icin yukaridaki PC'ye dokun.",
                    "Tap a PC above to connect."));
        }
    }

    // ------------------------------------------------------------- style ----

    private TextView section(String text) {
        TextView view = new TextView(this);
        view.setText(text);
        view.setTextColor(ACCENT);
        view.setTextSize(13);
        view.setPadding(0, dp(20), 0, dp(2));
        return view;
    }

    private LinearLayout labelled(String text, android.view.View container) {
        TextView label = new TextView(this);
        label.setText(text);
        label.setTextColor(MUTED);
        label.setTextSize(13);
        label.setPadding(0, dp(10), 0, dp(2));
        LinearLayout wrap = new LinearLayout(this);
        wrap.setOrientation(LinearLayout.VERTICAL);
        wrap.addView(label);
        wrap.addView(container);
        return wrap;
    }

    private void style(EditText edit, int size) {
        edit.setTextSize(size);
        edit.setTextColor(TEXT);
        edit.setHintTextColor(0xFF6B7280);
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(FIELD);
        bg.setCornerRadius(dp(8));
        edit.setBackground(bg);
        edit.setPadding(dp(10), dp(8), dp(10), dp(8));
    }

    private void tint(Button button, int color, int textColor) {
        button.setBackgroundTintList(ColorStateList.valueOf(color));
        button.setTextColor(textColor);
    }

    private EditText number(String label, int value, LinearLayout row) {
        LinearLayout cell = new LinearLayout(this);
        cell.setOrientation(LinearLayout.VERTICAL);
        cell.setPadding(dp(2), 0, dp(8), 0);

        TextView text = new TextView(this);
        text.setText(label);
        text.setTextColor(MUTED);
        text.setTextSize(12);
        cell.addView(text);

        EditText edit = new EditText(this);
        edit.setText(String.valueOf(value));
        edit.setInputType(InputType.TYPE_CLASS_NUMBER);
        edit.setSingleLine(true);
        style(edit, 16);
        cell.addView(edit);

        row.addView(cell, new LinearLayout.LayoutParams(0,
                ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        return edit;
    }

    private void updateBitrateLabel() {
        if (bitrateLabel != null && bitrate != null) {
            bitrateLabel.setText((bitrate.getProgress() + 2) + " Mbit/s");
        }
    }

    /** Fills the stream fields with values that suit this tablet's panel. */
    private void matchDevice() {
        DisplayMetrics dm = getResources().getDisplayMetrics();
        int dw = Math.min(1280, dm.widthPixels) & ~1;
        int dh = Math.min(800, dm.heightPixels) & ~1;
        width.setText(String.valueOf(dw));
        height.setText(String.valueOf(dh));
        fps.setText(dh > 720 ? "30" : "40");
        status.setText(Strings.t(
                "Cihaza gore: " + dw + "x" + dh + " @ " + (dh > 720 ? 30 : 40) + " fps",
                "Matched device: " + dw + "x" + dh + " @ " + (dh > 720 ? 30 : 40) + " fps"));
    }

    // --------------------------------------------------------- discovery ----

    /**
     * Looks for PCs and lists them. Wi-Fi broadcast first, then localhost (USB
     * cable with `adb reverse`). Never connects on its own: the user touches a
     * row, or presses Connect, so the settings remain usable.
     */
    private void scan() {
        status.setText(Strings.t("PC araniyor...", "Searching for PC..."));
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
                    all.add(new Discovery.Found("127.0.0.1", Strings.t("USB (kablo)", "USB (cable)")));
                }
                runOnUiThread(new Runnable() {
                    @Override
                    public void run() {
                        foundList.removeAllViews();
                        if (all.isEmpty()) {
                            status.setText(Strings.t(
                                    "PC bulunamadi. Ayni Wi-Fi aginda misin? Kablo icin USB "
                                            + "hata ayiklama acik olmali. IP'yi elle girip Baglan'a bas.",
                                    "No PC found. Same Wi-Fi network? For USB, enable USB "
                                            + "debugging. Enter the IP manually and press Connect."));
                            return;
                        }
                        for (Discovery.Found f : all) {
                            foundRow(f.ip, f.name + "\n" + f.ip + "  -  "
                                    + Strings.t("baglanmak icin dokun", "tap to connect"));
                        }
                        if (ip.getText().toString().trim().isEmpty()) {
                            ip.setText(all.get(0).ip);
                        }
                        status.setText(Strings.t("Baglanmak icin yukaridaki PC'ye dokun.",
                                "Tap a PC above to connect."));
                    }
                });
            }
        }).start();
    }

    /** One tappable PC entry in the found list. */
    private void foundRow(final String host, String label) {
        TextView row = new TextView(this);
        row.setText(label);
        row.setTextColor(TEXT);
        row.setTextSize(17);
        row.setPadding(dp(16), dp(12), dp(16), dp(12));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(0xFF1B222B);
        bg.setCornerRadius(dp(10));
        bg.setStroke(dp(1), 0xFF2A3542);
        row.setBackground(bg);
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
                status.setText(Strings.t("Baglaniyor: ", "Connecting: ") + host);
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

    // ------------------------------------------------------------ connect ----

    private void connect() {
        connect(true);
    }

    private void connect(boolean rememberHost) {
        String host = ip.getText().toString().trim();
        if (host.isEmpty()) {
            status.setText(Strings.t("PC IP gir.", "Enter the PC IP."));
            return;
        }

        int w = value(width, 1280);
        int h = value(height, 800);
        int f = Math.max(10, Math.min(120, value(fps, 30)));
        int mb = bitrate.getProgress() + 2;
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
