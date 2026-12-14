# Nostr discovery

Settings â†’ Infra â†’ Discovery offers a third mode beside "Automatic" and "Custom
self-hosted": **Nostr relays**. It replaces *how a device's address is published
and looked up*. It does not replace anything else â€” in particular, it does not
replace an iroh relay.

> **Discovery is not transport.** A Nostr relay stores a small signed record
> saying "endpoint `X` can be reached at relay `R`". It never carries file data,
> and it cannot open a path through a NAT. A direct QUIC connection, or an iroh
> relay when a direct path is impossible, still does that.

## What a record looks like

One addressable Nostr event, kind `30078` (NIP-78 app data):

| Field | Value |
| --- | --- |
| `pubkey` | the device's **derived** secp256k1 key (see below) |
| `d` tag | `iroh:ep:<hex sha256(endpoint_id)>` |
| `content` | `{"v":1,"relay_url":"â€¦","ts":â€¦,"exp":â€¦}` â€” `addrs` omitted unless direct-address publishing is enabled |
| `sig` tag | hex ed25519 signature **by the iroh endpoint key** |
| `expiration` tag | NIP-40 expiry, mirrored from `exp` |

There is deliberately **no `t` tag**: a searchable tag would let one filter
return every DashBeam device.

### Why the payload has its own signature

A valid Nostr signature only proves *who wrote the event*. Anyone can generate a
keypair and publish a record claiming to be someone else's endpoint. The `sig`
tag is an ed25519 signature by the iroh endpoint key over

```
"dashbeam/nostr-endpoint-record/v1" â€– endpoint_id â€– received content bytes
```

and it is checked against the endpoint id being resolved. Because the endpoint id
is inside the signed message but nowhere in the published body, a relay index
cannot enumerate endpoints, and a record cannot be replayed for a different
device.

Signature verification runs over the bytes as received, never over a
re-serialization.

### Why the device has its own Nostr key

Nostr is secp256k1/BIP-340; iroh is ed25519. The key spaces are disjoint, so no
key is reused. The Nostr identity is derived:

```
secp256k1(SHA-256("dashbeam/nostr-key/v1" || iroh_secret || counter))
```

`counter` is one byte, starting at `0x00`. It is incremented only if the hash
is not a valid secp256k1 scalar (a ~2^-128 event), so in practice it is always
`0x00` — but an implementation that omits the byte derives a different
identity, so it is part of the formula rather than an afterthought.

Deterministic (the same device always has the same npub), domain-separated from
the record signature, and never the user's own Nostr identity â€” the app never
asks for an `nsec`. A second domain, `dashbeam/nostr-msg-key/v1`, is reserved for
messaging so a relay cannot link a discovery record to a future DM inbox.

## Behaviour

- **Publish** on the control endpoint and on the ephemeral sender. The receive
  path and the metadata endpoint are **resolve-only**: accepting a ticket must
  never announce your device.
- **Coalesced.** iroh reports every address change; a single task debounces them
  (2 s) and republishes every 30 min, well inside the 1 h record TTL.
- **Resolve** queries every configured relay in parallel, takes the first valid
  record, then keeps listening for 300 ms so a slower relay holding a fresher
  record still wins. Results are cached for 60 s.
- **Never fails upward.** A dead relay, a rejected event, or an expired record
  all collapse to "not found", so one bad relay cannot poison a lookup another
  relay could answer.
- **Relay list** is capped at 8. Defaults are `wss://nos.lol`,
  `wss://relay.ditto.pub`, `wss://relay.primal.net`; all three advertise
  NIP-01/09/11/40 and accept a publish (verified by the live-relay tests).

## What a relay can and cannot see

| Sees | Does not see |
| --- | --- |
| The publishing IP and the resolving IP | Any file data, ever |
| That *some* device updated its address, and when | The endpoint id (only its hash appears) |
| Your home iroh relay URL, and therefore roughly where you are | Your real Nostr identity or `nsec` |
| Your direct IPs, **only if** direct-address publishing is enabled | Who you transfer to |

Nostr is a public archive, not a TTL-bound DNS answer: events are stored until
they expire, and a relay operator or scraper can read all of them. If that
matters, point the mode at a relay you control â€” the same privacy lever as the
pkarr mode, not something the wire format can fix.

## Relay requirements

- `wss://` with a **publicly-trusted** certificate. DashBeam uses bundled Mozilla
  roots for relay TLS so behaviour is identical on every platform; a relay with a
  private CA belongs on the pkarr path, which trusts OS roots.
- Must accept kind `30078`. NIP-11 cannot report this, so **Test connection** does
  a real publish-and-read-back per relay and reports each one separately. One
  healthy relay is enough.

## Platform support

Desktop and Android, verified end to end on both: two devices with the same relay
list reported every relay healthy and found each other **by key with no ticket
pasted**, transferring files and text in both directions. A restart test
confirmed the record reappears without both devices staying online, and a
negative test with disjoint relay lists confirmed the list is load-bearing rather
than decorative.

The web build falls back to automatic discovery: browsers have no persistent
endpoint to publish and no way to run the background publisher.

## Testing

`nostr-discovery` is off by default, so every command names it explicitly:

```bash
# everything except the network tests
cargo test --manifest-path engine/Cargo.toml -p sendme-protocol --features nostr-discovery

# publish and resolve against the three default relays (needs the internet)
cargo test --manifest-path engine/Cargo.toml -p sendme-protocol \
  --features nostr-discovery --lib live_relays -- --ignored --nocapture
```

The live tests exist because a BIP-340 signing bug once passed every
self-consistency check and was only caught when a real relay checked the
signature with libsecp256k1. `nostr/bip340_tests.rs` pins that class of bug with
reference vectors.
