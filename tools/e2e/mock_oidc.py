# Usage: python3 -I tools/e2e/mock_oidc.py 8098, then set it up in Settings
# with issuer http://127.0.0.1:8098 and client ID pull-web (no secret).
# A mock OIDC provider that approves at once: /authorize redirects straight
# back with a code; /token returns an RS256 ID token carrying the nonce.
import base64, json, time, urllib.parse, sys
from http.server import BaseHTTPRequestHandler, HTTPServer
from cryptography.hazmat.primitives.asymmetric import rsa, padding
from cryptography.hazmat.primitives import hashes

PORT = int(sys.argv[1]); ISS = f"http://127.0.0.1:{PORT}"
key = rsa.generate_private_key(public_exponent=65537, key_size=2048)
pub = key.public_key().public_numbers()
b64 = lambda b: base64.urlsafe_b64encode(b).rstrip(b"=").decode()
i2b = lambda i: i.to_bytes((i.bit_length() + 7) // 8, "big")
nonces = {}

class H(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def send_json(self, v):
        b = json.dumps(v).encode(); self.send_response(200)
        self.send_header("Content-Type", "application/json"); self.send_header("Content-Length", str(len(b))); self.end_headers(); self.wfile.write(b)
    def do_GET(self):
        u = urllib.parse.urlparse(self.path); q = dict(urllib.parse.parse_qsl(u.query))
        if u.path == "/.well-known/openid-configuration":
            self.send_json({"issuer": ISS, "authorization_endpoint": ISS + "/authorize", "token_endpoint": ISS + "/token", "jwks_uri": ISS + "/jwks"})
        elif u.path == "/jwks":
            self.send_json({"keys": [{"kty": "RSA", "kid": "k1", "alg": "RS256", "use": "sig", "n": b64(i2b(pub.n)), "e": b64(i2b(pub.e))}]})
        elif u.path == "/authorize":
            code = "c" + str(time.time_ns()); nonces[code] = (q["nonce"], q["client_id"])
            self.send_response(302); self.send_header("Location", q["redirect_uri"] + "?" + urllib.parse.urlencode({"code": code, "state": q["state"]})); self.end_headers()
        else:
            self.send_response(404); self.end_headers()
    def do_POST(self):
        body = dict(urllib.parse.parse_qsl(self.rfile.read(int(self.headers["Content-Length"])).decode()))
        nonce, aud = nonces.pop(body["code"])
        now = int(time.time())
        h = b64(json.dumps({"alg": "RS256", "kid": "k1", "typ": "JWT"}).encode())
        c = b64(json.dumps({"iss": ISS, "aud": aud, "sub": "owner-42", "nonce": nonce, "iat": now, "exp": now + 300, "email": "owner@example.org"}).encode())
        sig = key.sign(f"{h}.{c}".encode(), padding.PKCS1v15(), hashes.SHA256())
        self.send_json({"access_token": "x", "token_type": "Bearer", "id_token": f"{h}.{c}.{b64(sig)}"})

HTTPServer(("127.0.0.1", PORT), H).serve_forever()
