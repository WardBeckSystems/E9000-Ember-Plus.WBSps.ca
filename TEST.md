# Test: EMBER+

## Automated

From the XTM ([XTM.WBSps.ca](https://github.com/WardBeckSystems/XTM.WBSps.ca)):

```sh
node tools/module-test.mjs Ember-Plus.WBSps.ca
```

It runs [test/module-test.json](test/module-test.json): links, `cargo test -p wbs-ember`, the XTM headless (the EMBER+ modules on the page), and `GET /api/ember` when the Tap answers.

`cargo test -p wbs-ember` covers:

- BER: integers, reals (all forms), relative OIDs, definite and indefinite lengths, high tag numbers.
- S101: escaping, CRC, multi-packet messages, keep-alives.
- Glow: every element kind and command, nested and qualified, round trip.
- Another provider's recorded root reply read.
- The WBS Ember tree: the IS-12 devices by oid, the router matrix, the IS-05 receivers, and the unsaid name absent from every byte.
- Writes: refused with CONTROL off; parameters, enums, crosspoints and functions with it on.
- Over a socket: the tester passes the tree and flags one that lies; a consumer's set, connect and invoke.

## By hand

1. DISCOVERY ▸ EMBER+. PROVIDERS: click **WBS Ember tree · THIS TAP**. VIEWER: `WBS Ember tree` ▸ `NMOS-IS-12` lists every module; open one: its DeviceManager, its API blocks and its parameters, the same oids as NMOS IS-12 shows.
2. `connections` ▸ `router`: the crosspoint grid; the routes the ROUTER tab shows are lit.
3. **TEST**: every lamp green (walk: some thousands of elements).
4. With CONTROL off, click a crosspoint: it stays as it was (refused). With CONTROL on, it changes, and the ROUTER tab follows. Turn CONTROL off again.
5. Any other Ember+ consumer (Lawo's Ember+ Viewer, for one) on `<tap>:9000` sees the same tree.
