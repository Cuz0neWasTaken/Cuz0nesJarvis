"""Make a self-signed certificate for the phone dashboard, unique to each user."""
import datetime
import hashlib

from core.paths import DATA_DIR

# SHA-256 of the certificate that shipped in the old public zip. Its private key
# is public too, so anyone still holding it gets a fresh one.
_LEAKED_CERT_SHA256 = "0712bbab4a1f37cc1011de177ca5dfdd661c82b99ab04e1bee1646ac667ac624"


def ensure_certs() -> None:
    folder = DATA_DIR / "config" / "certs"
    key_path, crt_path = folder / "jarvis.key", folder / "jarvis.crt"
    if key_path.exists() and crt_path.exists():
        if hashlib.sha256(_normalised(crt_path)).hexdigest() != _LEAKED_CERT_SHA256:
            return
    try:
        from cryptography import x509
        from cryptography.hazmat.primitives import hashes, serialization
        from cryptography.hazmat.primitives.asymmetric import rsa
        from cryptography.x509.oid import NameOID

        key = rsa.generate_private_key(public_exponent=65537, key_size=2048)
        name = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, "JARVIS")])
        now = datetime.datetime.now(datetime.timezone.utc)
        cert = (
            x509.CertificateBuilder()
            .subject_name(name).issuer_name(name)
            .public_key(key.public_key())
            .serial_number(x509.random_serial_number())
            .not_valid_before(now - datetime.timedelta(days=1))
            .not_valid_after(now + datetime.timedelta(days=825))
            .sign(key, hashes.SHA256())
        )
        folder.mkdir(parents=True, exist_ok=True)
        key_path.write_bytes(key.private_bytes(
            serialization.Encoding.PEM,
            serialization.PrivateFormat.TraditionalOpenSSL,
            serialization.NoEncryption(),
        ))
        crt_path.write_bytes(cert.public_bytes(serialization.Encoding.PEM))
    except Exception as e:
        print(f"[Certs] Could not create certificate, dashboard will use HTTP: {e}")


def _normalised(path) -> bytes:
    return path.read_bytes().replace(b"\r\n", b"\n")
