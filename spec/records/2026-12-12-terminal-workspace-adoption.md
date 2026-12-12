# Hosted Terminal workspace adoption

Server consumes the published Terminal 0.10.0 package on Notes API 0.13 and
Design Core 0.16. The same package supplies Desktop with the workspace, inline
palette, settings, activity and the Rex skill. The host owns transport and vault
admission. Tab moves require a compatible connected Rex host.

The registry transition binds the manifest, lockfile, verified package metadata
and canonical chapters to the reviewed source. Fresh installation and hosted
Terminal interactions qualify the consumer.

The released tarball matches npm's SHA-512 integrity and the v0.10.0 source
commit 09d4d68f00d773e5f0107413947a00d4f5e0a91e. It contains the Rex skill,
runtime manifest and Ghostty WASM. The frozen install resolved this version.

All 16 hosted Terminal story checks passed on 0.7.0. The first run with the
release and the shared 12px size failed all 16 checks because the glyph test
counted only solid pixels. It now measures coverage of each expected ANSI colour
and retains the aggregate minimum of 100 solid-pixel equivalents. Both sizes
and themes pass all 16 checks. Multiple Terminals verifies independent working
directories, shell output and switching tabs inside the original leaf.
