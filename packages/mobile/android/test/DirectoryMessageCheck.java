package org.readmd.mobile;

import java.io.IOException;
import java.lang.reflect.Method;
import java.util.*;

/** Executes the actual MainActivity static string mapper on a host JVM.
 * Android API classes are linkage stubs only: no Activity or UI is created. */
public final class DirectoryMessageCheck {
    private static int checks;
    private static void check(boolean result, String reason) { if (!result) throw new AssertionError(reason); checks++; }
    public static void main(String[] codes) throws Exception {
        Map<String, String[]> expected = new LinkedHashMap<>();
        expected.put("directory_import_invalid_image", new String[]{"图片已损坏", "image is damaged"});
        expected.put("directory_import_unsupported_image", new String[]{"部分 WebP 变体", "some WebP variants"});
        expected.put("directory_import_encoding", new String[]{"编码", "encoding"});
        expected.put("directory_import_references", new String[]{"图片引用", "Image references"});
        expected.put("directory_import_analysis_failed", new String[]{"解析校验", "analysis could not be completed"});
        expected.put("directory_import_budget", new String[]{"导入上限", "Import limit"});
        expected.put("directory_import_scope", new String[]{"所选目录", "selected folder"});
        expected.put("directory_import_cancelled", new String[]{"取消", "canceled"});
        check(codes.length == expected.size(), "all current Rust Error::code variants are supplied");
        for (String code : codes) check(expected.containsKey(code), "Rust error has an explicit tested user message: " + code);
        Method mapper = Class.forName("org.readmd.mobile.MainActivity").getDeclaredMethod("directoryMessage", Throwable.class);
        mapper.setAccessible(true);
        Locale previous = Locale.getDefault();
        try {
            for (int language = 0; language < 2; language++) {
                Locale.setDefault(language == 0 ? Locale.SIMPLIFIED_CHINESE : Locale.ENGLISH);
                for (Map.Entry<String, String[]> error : expected.entrySet()) {
                    String message = (String)mapper.invoke(null, new IOException(error.getKey()));
                    check(message.contains(error.getValue()[language]), "actual user text identifies " + error.getKey());
                    check(!message.contains("directory_import_"), "raw error codes are not exposed as user text");
                    check(message.contains(language == 0 ? "原件和草稿仍保留" : "Originals and drafts are retained"), "every refusal states originals and drafts are retained");
                }
                String privateText = "/synthetic/private-user-document.md credential=do-not-display";
                String unknown = (String)mapper.invoke(null, new IOException(privateText));
                check(!unknown.contains(privateText) && !unknown.contains("credential="), "unknown error details and paths do not enter the UI");
                String unsupported = (String)mapper.invoke(null, new IOException("directory_import_unsupported_image"));
                String corrupt = (String)mapper.invoke(null, new IOException("directory_import_invalid_image"));
                String encoding = (String)mapper.invoke(null, new IOException("directory_import_encoding"));
                String references = (String)mapper.invoke(null, new IOException("directory_import_references"));
                check(!unsupported.contains(language == 0 ? "WebP 暂不可导入" : "WebP import is temporarily unavailable"), "supported WebP variants are not described as unavailable");
                check(unsupported.contains("PNG") && unsupported.contains("JPEG") && unsupported.contains("GIF"), "unsupported variants retain a practical conversion suggestion");
                check(!unsupported.equals(corrupt), "unsupported WebP differs from corrupt image failure");
                check(!encoding.equals(references), "encoding failure differs from reference syntax failure");
                check(!unsupported.equals(unknown) && !corrupt.equals(unknown) && !encoding.equals(unknown) && !references.equals(unknown), "known failures do not fall through to the generic message");
            }
        } finally { Locale.setDefault(previous); }
        System.out.println("PASS: " + checks + " actual directory-message checks in Chinese/English (host static mapper; no Android UI claim)");
    }
}
