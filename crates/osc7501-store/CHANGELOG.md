# Changelog

All notable changes to `osc7501-store` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.1] - 2026-12-04

### Added

- `DecodedReport` with `Store::apply_decoded` and `Store::apply_decoded_with_changes`,
  for reports whose text another parser already decoded, such as the program
  status effect in libghostty-vt. The store validates the text with the parser's
  rules before changing any record.

## [0.1.0] - 2026-10-21

Initial release of the crate - per my read of the spec
[here](https://www.superlogical.com/rex/docs/build/program-status) and subsequent
guidance, this was mostly built with Codex.

The first place this crate will be used is in [`acdc`](https://github.com/nlopes/acdc).

[Unreleased]: https://github.com/nlopes/osc7501-rs/compare/osc7501-store-v0.1.1...HEAD
[0.1.1]: https://github.com/nlopes/osc7501-rs/compare/osc7501-store-v0.1.0...osc7501-store-v0.1.1
[0.1.0]: https://github.com/nlopes/osc7501-rs/releases/tag/osc7501-store-v0.1.0
