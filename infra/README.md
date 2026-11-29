# DashBeam self-hosting infrastructure

DashBeam works out of the box using n0's public iroh infrastructure. If you want
transfers to rely only on servers **you** control, you can self-host either or
both of the two independent pieces:

| Service | What it does | Directory |
| --- | --- | --- |
| **Relay** | Forwards encrypted packets and helps with NAT hole-punching when a direct connection isn't possible. | [`relay/`](relay/README.md) |
| **Discovery** | Maps a device's public key → its current address (pkarr over HTTPS; optionally also authoritative DNS on port 53). | [`dns/`](dns/README.md) |

These are **separate concerns** - you can self-host one, both, or neither:

- Self-host the **relay** only: your packets route through your relay, but
  devices are still discovered via n0's public servers.
- Self-host **discovery** only: device addresses are published/resolved on your
  server, but fallback packet forwarding still uses public relays.
- Self-host **both** for a fully private stack.

## Privacy model

- Transfers are always **end-to-end encrypted**; neither a relay nor a discovery
  server can read your files.
- A relay only sees encrypted packets it forwards. A discovery server only
  stores small, self-signed address records.
- Discovery records are **self-authenticating** (signed by each device's key), so
  the discovery server needs no shared secret. A relay may optionally require a
  shared token - see its README.

## Configuring DashBeam

Both services are configured in the app under **Settings → Infra**:

- **Relay** subsection → point at your relay URL(s). See
  [`relay/README.md`](relay/README.md).
- **Discovery** subsection → point at your discovery (pkarr) URL, and optionally
  a DNS origin if you enabled authoritative DNS. See [`dns/README.md`](dns/README.md).

For a private setup, configure the **same** relay and/or discovery settings on
**both** the sending and receiving devices - a publisher and a resolver must
agree on where records live, and both peers must be able to reach the relay.

### Paired devices

Your relay and discovery settings also apply to paired devices (presence and
in-app invites), not only to ticket transfers.

Paired devices tell each other their current relay whenever they connect, so a
pair keeps working when the two devices use different relay or discovery
settings. Both devices need a DashBeam version newer than 0.7.2. This does not
cover:

- **A relay that requires an auth token** - set the same relay URL and token on
  both devices.
- **Both devices changing settings while apart** - neither knows where the other
  moved. Put them on the same network once, with **Your discoverability** not
  set to **Off** on either, and they reconnect and exchange relays again.
- **Devices that have not connected since updating** - they have not exchanged
  relays yet. Same remedy, needed once.

One-time tickets keep working for transfers in the meantime, but they do not
restore the paired connection.

With the **Fallback policy** set to **Stay on custom relays**, a relay outage can
leave paired devices on other networks showing "Connecting…", for example when
both use that relay. Choose **Use public relays if needed** if you prefer
reachability over privacy.

> Custom relay and discovery are available on the native apps (desktop /
> mobile). The web build always uses the default public infrastructure.

## Deployment targets

Each service ships ready-to-use assets:

- **Fly.io** (`fly.toml`, plus a no-domain `fly.dev.toml` quick test)
- **Docker Compose** (`docker-compose.yml`)
- A thin **Dockerfile** wrapping the official pinned image

See each service's README for step-by-step instructions.
