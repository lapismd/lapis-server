# Final background-service image qualification

This supplements the [earlier feature image](2026-11-29-background-network-public-image.md).
Server PR168 adopts released API0.6.20, and PR167 lands the hosted teardown
follow-up. The resulting source is `52fb9fcca542f0c3abd8e881bf9f5617bdfd6c3d`.
Published API/Workspace ranges remain registry dependencies; no SDK overlay is
introduced. The source-qualified bank and custody contract remains unchanged.

[Exact-source Server CI](https://github.com/lapismd/lapis-server/actions/runs/46281792885)
and [image publication](https://github.com/lapismd/lapis-server/actions/runs/46281792765)
both succeed. The public `ghcr.io/lapismd/lapis-server:52fb9fc-slim` image is
verified after publication:

| Artifact                    | Verified identity                                                         |
| --------------------------- | ------------------------------------------------------------------------- |
| OCI index                   | `sha256:2ddbffd2a2183fbaeb090c867fc41200ce0f5bfe3a5cd8b41bb82cbac9c1b3cf` |
| Linux AMD64 manifest        | `sha256:afe30d6941206b40a69945d49f037a7400de599355e042e409bab1652aa2e157` |
| Linux ARM64 manifest        | `sha256:3603fa15568f8eaa1f003a3265c51384d03589c1faee562c89d8e8be889733d0` |
| Actual AMD64 unpacked bytes | `444624896`, below the unchanged `524288000` limit                        |
| Pulled OCI source label     | `52fb9fcca542f0c3abd8e881bf9f5617bdfd6c3d`                                |

The actual AMD64 pull and standard acceptance execute on Docker context
`omarchy`:

```sh
docker --context omarchy pull --platform linux/amd64 ghcr.io/lapismd/lapis-server:52fb9fc-slim
LAPIS_DOCKER_CONTEXT=omarchy sh scripts/test-image-slim.sh ghcr.io/lapismd/lapis-server:52fb9fc-slim
```

The script exits0. It proves UID1993, CLI/JJ/SSH, absent Homebrew/toolchain,
Homebrew configuration refusal, read-only startup, real OCI Mod executable and
hook installation, and clean shutdown. The pulled source label is independently
compared to the full source revision. ARM64 publication and attestations are
verified; actual ARM64 execution is not claimed.

Local retained receipts are `server-final52-oci-inspect.txt`,
`server-final52-oci-index.json`, `server-final52-labels.json`,
`server-final52-pull.log` and `server-final52-public-smoke.log` under the ignored
`.local` directory. Historical failed source attempts and earlier image receipts
remain unchanged.

This qualifies the final Server feature/input image separately from Desktop
catalog/merge gates, later image tag movement, live bank/provider/project
admission and Beancount ledger imports. Documentation-only closure changes do not
change these qualified runtime inputs.
