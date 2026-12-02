package org.readmd.mobile;

import java.io.IOException;
import java.util.HashMap;
import java.util.Map;
import java.util.Objects;

/** A picker result belongs to the page and request that launched it. No URI or
 * authorization is stored here, and request codes are never reused in an Activity. */
final class DocumentPickerState {
    static final class Ticket {
        final int code, kind;
        final long generation;
        final String request, token;
        Ticket(int code, int kind, long generation, String request, String token) {
            this.code = code; this.kind = kind; this.generation = generation; this.request = request; this.token = token;
        }
    }
    private long generation;
    private int next = 1000;
    private final Map<Integer, Ticket> outstanding = new HashMap<>();
    void nextPage() { generation++; }
    Ticket launch(int kind, String request, String token) throws IOException {
        if (request == null || token == null || next > 65534 || outstanding.size() >= 64)
            throw new IOException("document_picker_unavailable");
        Ticket ticket = new Ticket(next++, kind, generation, request, token);
        outstanding.put(ticket.code, ticket); return ticket;
    }
    Ticket take(int code) { return outstanding.remove(code); }
    boolean current(Ticket ticket, String request, String token) {
        return ticket != null && ticket.generation == generation && request != null && token != null
                && Objects.equals(ticket.request, request) && Objects.equals(ticket.token, token);
    }
}
