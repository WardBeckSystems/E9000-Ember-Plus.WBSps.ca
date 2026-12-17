# E9000 Ember+: the WBS Ember tree, an Ember+ viewer and a tester

Ember-Plus.WBSps.ca holds the **Ember+** module of the Ward-Beck Audio Tap: its face (`web/`) and its Tap plugin
(`rust/`, crate `wbs-ember`).

- The XTM shows it as the **EMBER+** tab of the Discovery bay. Each module has the model number **E9000**: the port of
  the tree. The text at the foot tells them apart.
- The Ward-Beck Audio Tap runs it (`/api/ember`, crate `wbs-ember`).
- The user asked for it (user, 2026-12-12: "an ember+ viewer and tester … I would like to transmit an ember tree that
  is all the NMOS-IS12 and connections as well"; "just call it WBS Ember tree").

## How to use

The tab has four modules. EMBER+ NODE serves this Tap's tree to other equipment. EMBER+ PROVIDERS lists the trees that
you can open. EMBER+ VIEWER shows the open tree. EMBER+ TEST checks it. To look at a tree, start at EMBER+ PROVIDERS:
click a provider, then open its nodes in the viewer. Other equipment can only read until you push CONTROL.

## Transmitter: the WBS Ember tree

The transmitter is an Ember+ provider (Glow DTD 2.50 over S101, TCP) on **:9000** (`WBS_EMBER_PORT`). While the
install profile announces, it serves each interface and announces itself on Bonjour as `_ember._tcp`. Else, it serves
this machine only (127.0.0.1). The provider builds the tree from the Tap as it is when a consumer asks:

| Path | Element | What |
|---|---|---|
| `1` | node **WBS Ember tree** | the Tap |
| `1.1` | node `identity` | product, host, version, port, control |
| `1.2` | node `NMOS-IS-12` | one node for each Tap module: its **NMOS IS-12 device** |
| `1.2.m.2` | node `DeviceManager` | module, uuid, serial, version, href (its IS-12 control), ncVersion |
| `1.2.m.3` | node `ClassManager` | the control classes that it uses |
| `1.2.m.<oid>` | node (`WbsApiEndpoint`) | an API block: `path`, `methods`, `value` (what GET answers), function `Post(body)` |
| `1.2.m.<oid>` | parameter (`Wbs*Parameter`) | a module parameter: boolean, real (range, step, unit), enum, string. An action is the function `Fire()`. |
| `1.3` | node `connections` | |
| `1.3.1` | matrix `router` | nToN: targets = the router's 44 destinations (RTR 1-12, INS CH 1-24, INS SG 1-8), sources = the MXL flows, connections = the routes |
| `1.3.2` | node `names` | the matrix's labels: `1` targets, `2` sources |
| `1.3.3` | node `IS-05` | one node for each NMOS receiver (the IS-05 bucket's list): id, sender, active, transport, node, device |

- The oids are the oids that the module's own IS-12 control gives its objects (`wbs_is12::model`). Thus the same
  object has the same number in both.
- The provider reads a directory that a consumer asked for (or a subscription) again each 1 s while the consumer stays
  connected. It sends only what changed. A write goes to each consumer at once.
- **CONTROL** is off by default. While it is off, a set gets the value as it is, an invocation fails, and a
  connection is refused. While it is on, each write goes through the module's own POST.
- The tree leaves out each module, path, label and value with one broadcaster's name (user, 2026-12-12: "BE SURE to
  not use the name CBC in this transmitter and ember receiver"; `tree::clean`, `tree::scrub`). A test walks the
  whole tree and checks that.

## Receiver: an Ember+ viewer

- Providers: this Tap's tree, the providers heard on Bonjour (`_ember._tcp`), and the providers added by hand
  (`host:port`; the default port is 9000).
- One provider is open at a time. It stays open while the face asks for it. The viewer walks only the nodes that are
  opened. It shows the fields of each element and sets parameters (an enum by its name). It invokes functions and
  shows their results. It shows a matrix as a crosspoint grid with its labels, and connects or disconnects each
  crosspoint.
- The viewer sends a keep-alive each 5 s, and answers the provider's keep-alives.

## Tester

TEST walks the whole tree of the open provider on a connection of its own and checks it. It is read only: it sets
nothing. Each check is a lamp: green pass, yellow warn, red fail.

| Check | Passes when |
|---|---|
| connect | the TCP connection opens (time) |
| keep-alive | a keep-alive request is answered (time) |
| root | GetDirectory on the root is answered with elements |
| framing | the CRC of each S101 frame is good, and no frame is broken (multi-packet messages counted) |
| decode | each message decodes as Glow |
| walk | the GetDirectory of each node and matrix is answered (elements, nodes, slowest answer) |
| numbers | each element has an identifier, unique among its siblings |
| parameters | each value is of its declared type, the value of an enum is one of its entries, min ≤ value ≤ max |
| matrices | targets and sources as counted; each connection is between a target and sources that it lists; the base paths of the labels are in the tree |
| functions | arguments and results are described |

## Controls

| Control | What it does |
|---|---|
| CONTROL (EMBER+ NODE) | Consumers can set, connect and invoke (off: read only). Lit in a warning colour while on. |
| ADVERTISE | Announces the WBS Ember tree on Bonjour (`_ember._tcp`) |
| TEST | Tests the open provider (or this Tap's tree) |
| The screen | `LOCAL`, `ON BONJOUR` or `SERVED`, the port and the number of consumers, or `PORT TAKEN`, `NO TAP` |
| The form | `host:port` and **Add**: adds a provider and opens it |
| EMBER+ PROVIDERS | One row for each provider. Click to open it in the viewer (lit while open). × forgets a provider added by hand. |
| EMBER+ VIEWER | The tree: click a node to open or close it, click an element to see its fields. Click the value of a read/write parameter to set it (Enter sends, Escape stops). INVOKE runs a function. A matrix shows its crosspoints (or a list and a CONNECT bar when it is too big). |
| EMBER+ TEST | The verdict, then one lamp for each check, with its detail |

## API

On the Tap, `localhost:8467`:

```
GET  /api/ember[?open=<host:port>&expand=<path>,<path>…]
                 {transmit, receive: {providers, manual, open}, test, events}
POST /api/ember  {"control": bool} | {"advertise": bool} | {"add": "host:port"} | {"remove": "host:port"}
                 | {"test": "host:port"}
                 | {"set": {addr, path: "1.2.3", value}}
                 | {"connect": {addr, path, target, sources: [..], operation: "absolute"|"connect"|"disconnect"}}
                 | {"invoke": {addr, path, arguments: [..]}}
```

| Field | Contents |
|---|---|
| `transmit` | `tree`, `port`, `local_only`, `control`, `advertise`, `announced`, `consumers[]` (`peer`, `since`, `watched`, `requests`) |
| `receive` | `providers[]` (`addr`, `name`, `mine` / `heard` / `manual`), `manual`, `open` (`addr`, `state`, `error`, `elements`, `known`, `results`, `stats`) |
| `test` | `addr`, `running`, `started`, `took_ms`, `verdict`, `elements`, `checks[]` (`name`, `grade`, `detail`) |
| `events[]` | `t`, `msg` (max. 100) |
| `announce` | The install profile announces |

The reply to a `POST` is the `GET` reply. The Tap keeps the settings in `ember.json` beside its log (`WBS_EMBER_FILE`
moves it). `WBS_EMBER_LIVE=1` serves each interface and announces, whatever the profile.

## Build with it

The crate is a member of the Tap's workspace. In a crate of that workspace:

```toml
wbs-ember.workspace = true
```

This example writes one parameter as Ember+ bytes and reads it back:

```rust
use wbs_ember::glow::{decode, elements, Element, Item, Kind, Value};
use wbs_ember::s101::{ember_frames, Decoder, Msg};

let mut gain = Element::new(Kind::Parameter, vec![1, 2, 3], "gain").described("Gain in dB");
gain.value = Some(Value::Real(-6.0));
let wire: Vec<u8> = ember_frames(&elements(&[gain])).concat(); // send these bytes over TCP

for msg in Decoder::default().push(&wire) {
    let Msg::Ember(payload) = msg else { continue };
    let Item::Element(e) = &decode(&payload).unwrap()[0] else { panic!("not an element") };
    assert_eq!((e.path.as_slice(), &e.value), (&[1, 2, 3][..], &Some(Value::Real(-6.0))));
}
```

Build and test it in the Tap: `cargo test -p wbs-ember`. The test compiles and runs the example (it is in
`rust/src/lib.rs`).

## Reuse it

- **The wire format alone**: `ber`, `s101` and `glow` need no Tap. Use them to read or write Ember+ in another program.
- **A consumer**: `conn::Conn` opens a provider, walks it, sets a value, connects a crosspoint and invokes a function.
- **A check**: `tester::run("host:port")` walks a provider and gives the list of checks.
- **A provider of your own tree**: write a `tree::Source` and give it to `provider::serve`.
- **In a Tap**: the host calls `wbs_ember::plug()`. This adds `/api/ember`.

## Files

| File | Job |
|---|---|
| `rust/src/lib.rs` | The port, the start, the devices list and `GET`/`POST /api/ember` |
| `rust/src/store.rs` | The shared state, `ember.json` and the events |
| `rust/src/bonjour.rs` | The announcement of the tree and the finder of other providers |
| `rust/src/provider.rs` | The provider on TCP: one thread for each consumer, the watch and the broadcast of writes |
| `rust/src/tree.rs` | The layout of the WBS Ember tree and its writes, over a `Source` |
| `rust/src/tap.rs` | The live Tap as the tree's `Source` (plugins, routes, parameters) |
| `rust/src/viewer.rs` | The Ember+ viewer: one open provider, its walk and its writes |
| `rust/src/tester.rs` | The tester: the walk of a whole tree and its checks |
| `rust/src/conn.rs` | One consumer connection (for the viewer and the tester) |
| `rust/src/glow.rs` | Glow, the Ember+ DTD: elements and commands, written and read |
| `rust/src/s101.rs` | S101, the framing of Ember+ over TCP |
| `rust/src/ber.rs` | BER, the part that Ember+ uses |
| `rust/src/plugin.rs` | The plugin for the Tap host: the route, the devices and the start |
| `rust/src/wire_tests.rs` | The tests over a socket: a recorded reply, the tester, a consumer's writes, a live tree |
| `rust/build.rs` | Writes the plugin's endpoint catalogue |
| `rust/tests/fixtures/getdir-root-reply.hex` | A root GetDirectory reply recorded from another provider |
| `web/index.ts` | The face (E9000): EMBER+ NODE, PROVIDERS, VIEWER and TEST |
| `web/ember.css` | The face's styles |
| `module.json` | The cards of the four modules: what each is, its engine and its guide |
| `test/module-test.json` | The checks for `tools/module-test.mjs` (see [TEST.md](TEST.md)) |

Ember+ mirrors the IS-12 device tree, and adds no state of its own to it. It reads the tree from the library
`wbs-nmos-model` (the Tap's `utils/nmos-model`), the same one that the IS-12 plugin serves. It does not depend on the
IS-12 plugin (the Tap's `host/tests/modular.rs`: a plugin depends only on libraries).

The BER, S101 and Glow code is written here, in Rust. A root GetDirectory reply recorded from another provider
([LikeDotAudio/APK.plugin.protocol.EMBER](https://github.com/LikeDotAudio/APK.plugin.protocol.EMBER), MIT) is a test
vector in `rust/tests/fixtures/`.

Where it is mounted:

- Tap: `modules/Ember-Plus.WBSps.ca` (`rust/` is a workspace member; the host calls `wbs_ember::plug()`).
- XTM: `Ember-Plus.WBSps.ca/`. `EmberView` mounts in `src/views/discovery-view.ts` (bucket page "EMBER+").
  `css/xtm.css` imports `web/ember.css`.

## Licence

Licensed under the Apache License 2.0 (see LICENSE and NOTICE). © 2016 Tony Kuzub, contributor and maintainer.
Ward-Beck Systems is a trademark.
