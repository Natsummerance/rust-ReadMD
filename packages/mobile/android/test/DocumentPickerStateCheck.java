package org.readmd.mobile;

/** Page/picker lifecycle only. No Android picker/runtime claim. */
public final class DocumentPickerStateCheck {
    private static int checks;
    private static void check(boolean result, String reason) { if (!result) throw new AssertionError(reason); checks++; }
    public static void main(String[] args) throws Exception {
        DocumentPickerState state = new DocumentPickerState();
        DocumentPickerState.Ticket previous = state.launch(13, "1", "old-page");
        check(state.current(previous, "1", "old-page"), "launched result matches its original page request");
        state.nextPage();
        DocumentPickerState.Ticket current = state.launch(13, "1", "new-page");
        check(previous.code != current.code, "new page never reuses an outstanding picker code");
        check(state.take(previous.code) == previous, "old result is associated with old ticket only");
        check(!state.current(previous, "1", "new-page"), "old result cannot finish or pollute a new page request with reused JS request ID");
        check(state.current(current, "1", "new-page"), "discarding old result preserves the current request");
        check(!state.current(current, null, null), "canceled pending request cannot receive a late result");
        check(!state.current(current, "2", "new-page"), "late result cannot finish a newer request on the same page");
        check(state.take(current.code) == current && state.take(current.code) == null, "each native result is consumed once");
        check(state.current(current, "1", "new-page"), "worker completion retains the original epoch ticket");
        state.nextPage();
        check(!state.current(current, "1", "new-page"), "async import completion after reload is discarded too");
        check(state.take(42) == null, "unowned activity result is not mistaken for document selection");
        System.out.println("PASS: " + checks + " document-picker lifecycle checks (host JDK; no device claim)");
    }
}
