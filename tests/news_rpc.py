"""Drive the mounted signed source route without exposing its credentials or URLs."""

import base64
import http.client
import os
import subprocess
from urllib.parse import urlsplit
from zlib import crc32

NAME = "Garden.S01E01.360p.H264.AAC.mp4"
SERVICE = "SourcePluginService"


def certificates(peer, mount):
    def openssl(*args):
        subprocess.run(["openssl", *args], cwd=peer, check=True, capture_output=True, timeout=15)

    key = ["-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes"]
    openssl(
        "req",
        "-new",
        "-x509",
        *key,
        "-keyout",
        "../issuer.key",
        "-out",
        str(mount / "news-ca.pem"),
        "-days",
        "1",
        "-subj",
        "/CN=Test CA",
        "-addext",
        "basicConstraints=critical,CA:TRUE",
    )
    openssl("req", "-new", *key, "-keyout", "server.key", "-out", "server.csr", "-subj", "/CN=localhost")
    (peer / "extensions").write_text("subjectAltName=IP:127.0.0.1\nextendedKeyUsage=serverAuth\n")
    openssl(
        "x509",
        "-req",
        "-in",
        "server.csr",
        "-days",
        "1",
        "-CA",
        str(mount / "news-ca.pem"),
        "-CAkey",
        "../issuer.key",
        "-CAserial",
        "issuer.srl",
        "-CAcreateserial",
        "-extfile",
        "extensions",
        "-out",
        "server.pem",
    )
    if os.getuid() == 0:
        os.chown(peer / "server.key", 65532, 65532)


def article(content, number, start, end):
    chunk = content[start:end]
    lines = [
        f"=ybegin part={number} total=2 line=128 size={len(content)} name={NAME}".encode(),
        f"=ypart begin={start + 1} end={end}".encode(),
    ]
    line = bytearray()
    for byte in chunk:
        value = (byte + 42) % 256
        line.extend((61, (value + 64) % 256) if value in (0, 9, 10, 13, 61) else (value,))
        if len(line) >= 128:
            lines.append(bytes(line))
            line.clear()
    if line:
        lines.append(bytes(line))
    footer = f"=yend size={len(chunk)} part={number} pcrc32={crc32(chunk):08x}"
    if number == 2:
        footer += f" crc32={crc32(content):08x}"
    lines.append(footer.encode())
    return b"".join((b"." if line.startswith(b".") else b"") + line + b"\r\n" for line in lines)


def prepare(peer, mount):
    certificates(peer, mount)
    subprocess.run(
        [
            "ffmpeg",
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=8:duration=2",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=300:duration=2",
            "-c:v",
            "libx264",
            "-g",
            "4",
            "-threads",
            "1",
            "-c:a",
            "aac",
            "-movflags",
            "+faststart",
            str(peer / NAME),
        ],
        check=True,
        timeout=30,
    )
    data = (peer / NAME).read_bytes()
    half = len(data) // 2
    segments = []
    for number, (start, end) in enumerate(((0, half), (half, len(data))), 1):
        body = article(data, number, start, end)
        (peer / f"part{number}").write_bytes(body)
        segments.append(f'<segment bytes="{len(body)}" number="{number}">part{number}@news.test</segment>')
    return (
        '<nzb xmlns="http://www.newzbin.com/DTD/2003/nzb">'
        f'<file subject="&quot;{NAME}&quot; yEnc (1/2)"><segments>'
        + "".join(segments)
        + "</segments></file></nzb>"
    )


def transfer(base, path, value, expected):
    endpoint = urlsplit(base)
    conn = http.client.HTTPConnection(endpoint.hostname, endpoint.port, timeout=5)
    try:
        conn.request("GET", path, headers={"Range": value})
        res = conn.getresponse()
        assert res.status == expected, ("mounted source", res.status, expected)
        return res.headers, res.read()
    finally:
        conn.close()


def exercise_news(runner):
    result = runner.rpc(
        "source_nntp",
        "ResolveStream",
        {
            "candidate": {"candidateId": "garden", "protocol": "RELEASE_PROTOCOL_USENET_NZB"},
            "episode": {"seasonNumber": 1, "episodeNumber": 1},
            "allowUncached": True,
            "rawPayload": base64.b64encode(runner.nzb.encode()).decode(),
        },
        SERVICE,
    )["stream"]
    url = urlsplit(result["streamUrl"])
    assert url.scheme == "https" and url.netloc == "media.example.org"
    assert url.path.startswith("/plugins/source_nntp/streams/")
    assert "sig=" in url.query and "exp=" in url.query
    path = url.path + "?" + url.query
    original = (runner.peer / NAME).read_bytes()
    n = len(original)
    assert int(result["sizeBytes"]) == n and result["supportsByteRange"]
    half = n // 2
    transfer(runner.base, url.path, "bytes=0-", 403)
    transfer(runner.base, path + "x", "bytes=0-", 403)
    transfer(runner.base, path, f"bytes={n}-", 416)
    headers, data = transfer(runner.base, path, f"bytes={half - 17}-{half + 32}", 206)
    assert headers["Content-Range"] == f"bytes {half - 17}-{half + 32}/{n}"
    assert data == original[half - 17 : half + 33]
    _, movie = transfer(runner.base, path, "bytes=0-", 206)
    assert movie == original
    frames = subprocess.run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-i",
            "pipe:0",
            "-an",
            "-frames:v",
            "2",
            "-pix_fmt",
            "gray",
            "-f",
            "rawvideo",
            "pipe:1",
        ],
        input=movie,
        capture_output=True,
        check=True,
        timeout=15,
    ).stdout
    size = 640 * 360
    assert len(frames) == size * 2 and frames[:size] != frames[size:]
    runner.rpc("source_nntp", "ReleaseSourceSession", {"sessionId": result["sessionId"]}, SERVICE)
    transfer(runner.base, path, "bytes=0-", 403)
    health = runner.rpc("source_nntp", "HealthCheck")
    assert health["details"]["active_sessions"] == health["details"]["index_bytes"] == "0"
    print("NNTP TLS, signed multipart 206, 403/416, changing decoded frames and release passed", flush=True)
