package org.readmd.mobile;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.nio.file.StandardOpenOption;
import java.security.MessageDigest;
import java.util.Base64;
import java.util.stream.Stream;

/** Host transport fixture around the production ExportStore; never an Android SAF claim.
 * stdin/stdout are a small tab/base64 protocol owned by the Node integration runner.
 * Only a newly created, marked workspace directory can receive synthetic output. */
public final class BundleArtifactStoreHarness {
    private final Path work, privateDirectory, target, events;
    private final String mode;
    private ExportStore store;
    private String transfer;
    private int sequence;

    private BundleArtifactStoreHarness(Path root, String mode) throws IOException {
        work = root.toRealPath();
        if (!Files.isRegularFile(work.resolve(".owned-bundle-native-host"), LinkOption.NOFOLLOW_LINKS)
                || !mode.matches("saved|cancel|corrupt|truncate|unreadable")) throw new IOException("invalid_owned_fixture");
        this.mode = mode;
        privateDirectory = work.resolve("native-private");
        Files.createDirectory(privateDirectory);
        target = work.resolve("selected-copy.zip");
        events = work.resolve("native-events.jsonl");
    }

    private void event(String phase) throws IOException {
        Files.write(events, ("{\"phase\":\"" + phase + "\"}\n").getBytes(StandardCharsets.UTF_8),
                StandardOpenOption.CREATE, StandardOpenOption.APPEND);
    }

    private void active(String value) throws IOException {
        if (store == null || !value.equals(transfer)) throw new IOException("invalid_transfer");
    }

    private void abandon() throws IOException {
        if (store != null) {
            try { store.close(); }
            finally { store = null; transfer = null; }
            event("private_snapshot_closed");
        }
    }

    private String command(String[] value) throws Exception {
        switch (value[0]) {
            case "begin":
                if (value.length != 4 || store != null) throw new IOException("invalid_begin");
                String name = new String(Base64.getDecoder().decode(value[2]), StandardCharsets.UTF_8);
                store = new ExportStore(privateDirectory, name, Long.parseLong(value[3]));
                if (!"application/zip".equals(ExportStore.mimeType(name))) throw new IOException("zip_required");
                transfer = "fixture-transfer-" + ++sequence;
                event("private_snapshot_opened");
                return transfer;
            case "chunk":
                if (value.length != 5) throw new IOException("invalid_chunk");
                active(value[2]);
                store.append(Integer.parseInt(value[3]), value[4]);
                event("chunk_accepted");
                return "accepted";
            case "save":
                if (value.length != 4) throw new IOException("invalid_save");
                active(value[2]);
                store.seal(Integer.parseInt(value[3]));
                store.requireStandalone(source -> { throw new AssertionError("ZIP must stay opaque"); }, () -> true);
                event("snapshot_sealed_before_picker_fixture");
                if (mode.equals("cancel")) {
                    event("picker_cancel_fixture");
                    abandon();
                    return "canceled";
                }
                try {
                    // The synthetic provider target is exclusive to this invocation.
                    // Match DocumentExport's close-before-readback ordering.
                    try (OutputStream output = Files.newOutputStream(target, StandardOpenOption.CREATE_NEW, StandardOpenOption.WRITE)) {
                        store.copyTo(output, () -> true);
                    }
                    event("target_output_closed");
                    if (mode.equals("corrupt")) {
                        byte[] bytes = Files.readAllBytes(target);
                        if (bytes.length == 0) throw new AssertionError("ZIP must not be empty");
                        bytes[0] ^= 1;
                        Files.write(target, bytes, StandardOpenOption.TRUNCATE_EXISTING);
                        event("simulated_same_length_corruption");
                    } else if (mode.equals("truncate")) {
                        byte[] bytes = Files.readAllBytes(target);
                        Files.write(target, java.util.Arrays.copyOf(bytes, bytes.length - 1), StandardOpenOption.TRUNCATE_EXISTING);
                        event("simulated_truncated_readback");
                    }
                    if (mode.equals("unreadable")) {
                        event("simulated_unreadable_readback");
                        store.verify(null, () -> true);
                    } else {
                        try (InputStream input = Files.newInputStream(target)) {
                            store.verify(input, () -> true);
                        }
                    }
                    event("actual_export_store_readback_verified");
                    abandon();
                    byte[] bytes = Files.readAllBytes(target);
                    Files.write(work.resolve("native-receipt.txt"),
                            (bytes.length + "\t" + digest(bytes) + "\n").getBytes(StandardCharsets.US_ASCII));
                    event("saved_reply_after_verification");
                    return "saved";
                } catch (IOException failure) {
                    event("actual_export_store_readback_rejected");
                    abandon();
                    // User-selected targets are retained even after failed verification.
                    throw new IOException("destination_unverified");
                }
            case "cancel":
                if (value.length != 3) throw new IOException("invalid_cancel");
                if (store != null) active(value[2]);
                abandon();
                event("transfer_canceled");
                return "canceled";
            case "close":
                if (value.length != 2) throw new IOException("invalid_close");
                abandon();
                try (Stream<Path> files = Files.list(privateDirectory)) {
                    if (files.findAny().isPresent()) throw new AssertionError("private snapshot leaked");
                }
                event("worker_closed_without_private_snapshot");
                return "bye";
            default: throw new IOException("invalid_operation");
        }
    }

    private static String digest(byte[] bytes) throws Exception {
        byte[] digest = MessageDigest.getInstance("SHA-256").digest(bytes);
        StringBuilder text = new StringBuilder();
        for (byte value : digest) text.append(String.format("%02x", value & 255));
        return text.toString();
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 2) throw new IllegalArgumentException("owned work directory and mode required");
        BundleArtifactStoreHarness worker = new BundleArtifactStoreHarness(Paths.get(args[0]), args[1]);
        try (BufferedReader input = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8))) {
            for (String line; (line = input.readLine()) != null;) {
                String[] value = line.split("\t", -1);
                if (value.length < 2 || !value[1].matches("[1-9][0-9]*") || line.length() > 46000) {
                    throw new IOException("invalid_fixture_protocol");
                }
                try {
                    String result = worker.command(value);
                    System.out.println(value[1] + "\tok\t" + Base64.getEncoder().encodeToString(result.getBytes(StandardCharsets.UTF_8)));
                } catch (IOException failure) {
                    worker.abandon();
                    // No content, path, URI, token or unchecked exception text crosses back.
                    System.out.println(value[1] + "\terror\t" + Base64.getEncoder().encodeToString("destination_unverified".getBytes(StandardCharsets.US_ASCII)));
                }
                System.out.flush();
                if (value[0].equals("close")) break;
            }
        } finally { worker.abandon(); }
    }
}
