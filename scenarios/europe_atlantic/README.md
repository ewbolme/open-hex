# Europe and the Atlantic, 1939

A scenario for Open-Hex: the European war from 1 September 1939 to early June 1945, with the North
Atlantic and the coast of North Africa. Six major powers (France, Germany, Italy, the USSR, the
United Kingdom and the USA) and 20 minor nations stand on a map of 192 × 108 hexes.

- **Scale:** about 45 km from hex to hex; a round is 14 days; the game lasts 150 rounds.
- **Units:** a ground unit stands for a corps or an army, an air wing for about a hundred aircraft,
  a ship for a capital ship, a squadron or a flotilla.
- **The American coast** (columns 0 to 35) has its own frame, and the ocean between it and Europe is
  not to scale.
- **Victory:** a side wins when all major powers of the other side have capitulated. Otherwise the
  side with more victory points after round 150 wins, and a tie goes to the Allies.

The pack holds data only: TOML and JSON files, no code and no art.

## Validate and pack

Run these commands from the root of the Open-Hex repository:

```sh
cargo run -p scenario_schema --features cli --bin open-hex-scenario -- validate scenarios/europe_atlantic
cargo run -p scenario_schema --features cli --bin open-hex-scenario -- pack scenarios/europe_atlantic --out europe_atlantic.openhex
```

The second command writes a single archive, which `validate` accepts as well.

## Change the map

Do not edit `data/map.json` by hand. It is derived from the map source in
`crates/europe_atlantic_harness`. Change the source, then run:

```sh
cargo run -p europe_atlantic_harness --bin regenerate-map
```

Every other file is written by hand. The name beside a coordinate is a comment for the reader.

## Licence

The pack is original work, dedicated to the public domain under CC0 1.0 Universal; see `LICENSE`.
