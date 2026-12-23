# Play with friends without port forwarding

A server at home (a Raspberry Pi, a PC behind a router) is usually not reachable from the
internet: the router would need a port forwarding, and some connections (mobile internet,
shared addresses of the provider) cannot get one at all. The tunnel makes the server reachable
without any router setup: the server connects **outward** to a relay, and friends join the
address the relay gives it.

```
friend ──▶ relay (<name>.tunnel.hybrid.local) ◀── your server at home
```

## Turn it on

In game (operator, level 4) or in the console:

```
/hybrid tunnel on
```

After a moment `/hybrid tunnel` shows the address, for example
`brave-otter-2741.tunnel.hybrid.local`. Click it to copy it, and give it to your friends: they add
it as a server address in Minecraft, like any other server. The address stays the same across
restarts.

| Command | What |
|---|---|
| `/hybrid tunnel` (`status`) | Whether the tunnel is on, the address (a click copies it), the relay, and why it waits or was refused. |
| `/hybrid tunnel on` | Connects to the relay; also after every restart until it is turned off. |
| `/hybrid tunnel on confirm` | The same for a server with `online-mode=false`, where `on` refuses: through the tunnel anyone on the internet can join under any name, also as an operator, and the connections are not encrypted. |
| `/hybrid tunnel off` | Disconnects. Players who joined through the tunnel are disconnected. |
| `/hybrid tunnel name <name>` | An own name: friends join `<name>.tunnel.hybrid.local`. 3 to 32 characters, `a-z`, `0-9` and `-`. The name belongs to your server as long as it comes online now and then; if another server has it, or the relay does not allow it (offensive or impersonating names, or a relay that gives generated names only), the status says so. `/hybrid tunnel name` alone goes back to the name the relay generated. |

The commands change `tunnel.enabled` and `tunnel.name` in `hybrid.toml`; `/hybrid config`
shows them as well.

## How it works and what it costs

- Off (the default), nothing runs.
- On, the server keeps one encrypted connection to the relay. For every player who joins, the
  server opens one more connection to the relay; the relay passes the player's traffic through
  unchanged. Minecraft encrypts it itself (online mode), so the relay cannot read it.
- The server sees each player's real address: bans by IP, the whitelist, rate limits and logs
  work as usual. It trusts that address only on connections it opened itself to the relay of
  its configuration. The relay signs each address with a key that only it and your server know,
  so nobody between them can make one up; the server refuses a connection without a valid
  signature. Relays of an older version do not sign yet and work as before.
- The server proves who it is with a key it creates on the first start of the tunnel:
  `tunnel.key` in the server folder. **Keep it with the server** (it is in backups of the
  folder): with the key, the address stays; a new key gets a new address. Do not share it.
- The relay limits players, bandwidth and new connections per server, so that it stays fair for
  everybody. When the relay is full, the server tries again by itself.

## The captcha of a public relay

A public relay may ask once, before the first tunnel, that a person confirms the server (a
Cloudflare Turnstile check), so it cannot be misused by automated servers. No account is
needed:

- The console and `/hybrid tunnel` show a link (`https://<relay>/captcha?t=...`). Open it in
  any browser, on any device, and solve the check. The server tries again every few seconds
  and connects by itself as soon as it is done.
- The relay then gives the server a pass, kept in `tunnel.pass` in the server folder and
  renewed by the relay while the tunnel is online. A running tunnel is never asked again, and a
  restart or a short drop (within 10 minutes, or within a day of the check) reconnects without
  a new check. Do not share the file; it only works with this server's key.
- In the browser version, the page opens the check in a small window before the start, and
  skips it while the server still has a valid pass.

The relay gives every server a readable generated name (`brave-otter-2741`); a relay may also
turn own names off, then `/hybrid tunnel` says so and offers to go back to the generated name.

## Several relays

The relay address may stand for several relays, for example one in Europe and one in America.
The server then asks each of them how long the way is and how busy it is, connects to the best
one with room, and moves to the next one by itself when its relay is down or full. The address
your friends use stays the same on every relay. `/hybrid tunnel` shows which relay the server
uses and how many milliseconds away it is. To keep the server on one relay, put its id into
`hybrid.toml`:

```toml
[tunnel]
relay-pin = "eu1"
```

A relay may ask a tunnel to move: after a long session (the public relay: 24 hours) or when it
has nearly used up its traffic for the month. The server then connects again, to the best other
relay (or to the same one after a long session), and sends its players there with a Minecraft
transfer to the address they joined: they see a short loading screen and are back where they
were, saved like after any rejoin. These transfers are let in also with `accepts-transfers`
off. When no other relay has room, the server stays where it is. Players on Minecraft before
1.20.5 cannot be transferred and join again by themselves.

The default relay is the default public relay of the Hybrid project. Players on a server
that is also reachable directly (port forwarding, a hosting provider) do not need the tunnel.
