package com.eymen.tabscreen;

/**
 * Tiny two-language string table. English is the default; the settings screen
 * has a toggle that flips it and recreates the activity.
 */
final class Strings {
    static boolean en = true;

    private Strings() {
    }

    static String t(String tr, String eng) {
        return en ? eng : tr;
    }
}
