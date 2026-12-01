package org.readmd.mobile;

import java.net.URI;
import java.net.URISyntaxException;

/** Exact origin checks; never match host names by suffix or substring. */
final class ReaderPolicy {
    private final String authority;

    ReaderPolicy(String url) {
        URI value = parse(url);
        if (value == null || !"http".equals(value.getScheme())
                || !"127.0.0.1".equals(value.getHost()) || value.getPort() < 1
                || value.getPort() > 65535 || value.getRawUserInfo() != null
                || !"/".equals(value.getRawPath()) || value.getRawQuery() != null
                || value.getRawFragment() != null) {
            throw new IllegalArgumentException("invalid_kernel_origin");
        }
        authority = "127.0.0.1:" + value.getPort();
        if (!authority.equals(value.getRawAuthority())) {
            throw new IllegalArgumentException("invalid_kernel_origin");
        }
    }

    boolean sameOrigin(String url) {
        URI value = parse(url);
        return value != null && "http".equals(value.getScheme())
                && authority.equals(value.getRawAuthority()) && value.getRawUserInfo() == null;
    }

    boolean isReader(String url) {
        URI value = parse(url);
        return sameOrigin(url) && "/".equals(value.getRawPath()) && value.getRawQuery() == null;
    }

    private static URI parse(String value) {
        if (value == null) return null;
        try { return new URI(value); }
        catch (URISyntaxException error) { return null; }
    }
}
