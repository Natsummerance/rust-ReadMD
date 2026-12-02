#!/usr/bin/env python3
"""Independent test of our real writer's EPUB; never a runtime ZIP reader."""
import argparse
import hashlib
import posixpath
from pathlib import Path
import xml.etree.ElementTree as ET
from zipfile import ZIP_STORED, ZipFile


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("artifact", type=Path)
    parser.add_argument("--expect-text", default="Exact frozen prose.")
    args = parser.parse_args()
    data = args.artifact.read_bytes()
    assert 0 < len(data) <= 32 * 1024 * 1024, "artifact size bound"
    with ZipFile(args.artifact) as archive:
        entries = archive.infolist()
        names = [entry.filename for entry in entries]
        assert len(names) == len(set(names)), "duplicate ZIP names"
        assert all(not name.startswith("/") and ".." not in name.split("/") for name in names), "unsafe ZIP names"
        assert sum(entry.file_size for entry in entries) <= 128 * 1024 * 1024, "test extraction budget"
        assert entries[0].filename == "mimetype" and entries[0].compress_type == ZIP_STORED
        assert archive.read("mimetype") == b"application/epub+zip"
        assert archive.testzip() is None, "ZIP CRC verification"
        container = ET.fromstring(archive.read("META-INF/container.xml"))
        rootfiles = container.findall(".//{urn:oasis:names:tc:opendocument:xmlns:container}rootfile")
        assert len(rootfiles) == 1 and rootfiles[0].attrib["media-type"] == "application/oebps-package+xml"
        package_path = rootfiles[0].attrib["full-path"]
        package = ET.fromstring(archive.read(package_path))
        ns = {"opf": "http://www.idpf.org/2007/opf"}
        manifest = {item.attrib["id"]: item for item in package.findall("opf:manifest/opf:item", ns)}
        spine = package.findall("opf:spine/opf:itemref", ns)
        assert manifest and spine, "EPUB manifest/spine"

        def item_path(item):
            return posixpath.normpath(posixpath.join(posixpath.dirname(package_path), item.attrib["href"]))

        chapters = []
        for reference in spine:
            item = manifest[reference.attrib["idref"]]
            assert item.attrib["media-type"] == "application/xhtml+xml"
            chapters.append("".join(ET.fromstring(archive.read(item_path(item))).itertext()))
        text = "\n".join(chapters)
        assert args.expect_text in text and "Later pending proposal" not in text, "frozen chapter text"
        images = [archive.read(item_path(item)) for item in manifest.values() if item.attrib["media-type"].startswith("image/")]
        assert images and any(image.startswith(b"\x89PNG\r\n\x1a\n") for image in images), "frozen PNG embedded"
    print(f"PASS: real EPUB ZIP/CRC/container/OPF/spine/text/images; {len(data)} bytes; SHA-256 {hashlib.sha256(data).hexdigest()}")


if __name__ == "__main__":
    main()
