# Release keys (public halves)

pull-web checks a firmware upload's signature with the same public key the
device has compiled in, so a wrong or unsigned file is refused on upload.

| File | Copied from |
|---|---|
| `hub-ota.pub.pem` | pull-hub `keys/hub-ota.pub.pem` |
| `shotstopper-ota.pub.pem` | AcaiaArduinoBLE `examples/shotStopper/ota.h` (`UPDATE_PUBKEY`) |

The private keys never come here. When a device gets a new key pair, copy
its public half here too (a test compares them when the repos sit next to
this one).
