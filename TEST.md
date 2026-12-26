# Test: E9000 EMBER+

## Automated test

From a clone of this repository alone: `node test/run.mjs` (it fetches the shell that
[module-interface.json](module-interface.json) names and writes `test/results/`; the guide is "Test a module" in the XTM's
[docs/SDK.md](https://github.com/WardBeckSystems/XTM.WBSps.ca/blob/main/docs/SDK.md#test-a-module)).

Run this command in the XTM ([XTM.WBSps.ca](https://github.com/WardBeckSystems/XTM.WBSps.ca)):

```sh
node tools/module-test.mjs Ember-Plus.WBSps.ca
```

The command uses [test/module-test.json](test/module-test.json). It checks these items:

| Check | What it checks |
|---|---|
| Links | The links in the documents |
| `cargo test -p wbs-ember` | See the list below |
| The XTM, headless, on DISCOVERY | The modules `.em-node`, `.em-viewer` and `.em-test` on the page, and the model number `E9000` |
| `GET /api/ember` (only when the Tap answers) | The keys `transmit`, `receive`, `test`, `events` |

`cargo test -p wbs-ember` checks these items:

- The example of "Build with it" in the README.
- BER: integers, reals (all forms; binary reals against the octets of Lawo's libember), relative OIDs, definite and indefinite lengths, high tag numbers.
- S101: the escape, the CRC, multi-packet messages, keep-alives; a message over 16 MiB is dropped and the connection
  closed; packets with no first packet are dropped; an empty packet gives no message.
- Glow: each element kind and command, nested and qualified, round trip; an unknown element, a bad number or a newer
  root content drops only itself (a warning); templates are read.
- A recorded root reply of another provider.
- The factor, formula, default, schema, template and matrix parameter fields, round trip; the tester checks the
  default and the factor.
- The viewer refuses a value or an argument of the wrong type and a wrong number of arguments, sends nothing for it,
  and stays connected.
- Offline nodes are not walked, and are walked when they come online.
- Streams: integer, real, zero and octet entries (all 18 formats); the viewer subscribes while a node is open; the
  tester checks the stream descriptors.
- A dead provider: the viewer ends with an error when keep-alives get no answer; a write to a provider that never
  reads ends in an error.
- The WBS Ember tree: the IS-12 devices by oid, the router matrix, the IS-05 receivers, and the unsaid name in no
  byte.
- Writes: refused with CONTROL off; parameters, enums, crosspoints and functions with CONTROL on.
- Over a socket: the tester passes the tree and finds a tree that is not correct; a consumer's set, connect and
  invoke.
- Hold-to-talk keys: a closed connection releases the key, a key that two consumers hold is released by the last,
  and a silent consumer is closed after 3 seconds and its key released. A latched key is not touched.

To test a live provider (WBS_EMBER_TEST_ADDR, default 127.0.0.1:9000), run `cargo test -p wbs-ember -- --ignored`.

## Test by hand

1. Open DISCOVERY ▸ EMBER+. In EMBER+ PROVIDERS, click **WBS Ember tree · THIS TAP**. In EMBER+ VIEWER, open `WBS Ember tree` ▸
   `NMOS-IS-12`: make sure that it lists each module. Open one: make sure that it shows its DeviceManager, its API
   blocks and its parameters, with the same oids as NMOS IS-12 shows.
2. Open `connections` ▸ `router`. Make sure that the crosspoints of the routes that the ROUTER tab shows are lit.
3. Push **TEST**. Make sure that each lamp is green (walk: some thousands of elements).
4. With CONTROL off, click a crosspoint: make sure that it stays as it was (refused). With CONTROL on, make sure that
   it changes, and that the ROUTER tab follows. Turn CONTROL off again.
5. Connect another Ember+ consumer (for example Lawo's Ember+ Viewer) to `<tap>:9000`. Make sure that it shows the
   same tree.

Last test by hand: not recorded.

## Test this repository alone

A clone of this repository is enough: the shared crates come from git.

```sh
cargo test --locked --manifest-path rust/Cargo.toml
```
