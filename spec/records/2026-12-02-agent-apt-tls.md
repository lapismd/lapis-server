# Agent image APT transport

Server PR #177 ARM qualification failed twice while downloading
`libsqlite3-0_3.45.1-1ubuntu2.12_arm64.deb` from the HTTP Ubuntu archive.
The package returned 404. Fresh HTTPS indices selected an available 2.11
package, and the unchanged install succeeded in a fresh Omarchy ARM64 probe.

The source fix bootstraps CA certificates from the signed APT repository, then
uses HTTPS for fresh package indices and dependency installation. It introduces
no package-version pin, audit exception or weakened verification. Exact agent
image validation and canonical checks are running on Omarchy; hosted checks
remain required before merging.
