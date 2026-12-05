//! Native verification of the release envelope retained by the installer.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use ring::signature::{ED25519, UnparsedPublicKey};
use serde_json::Value;

// The official Ed25519 roots also used by the Notes installer.
const RELEASE_KEYS: &[(&str, &str)] = &[
    (
        "lapis-plugin-release-2026-06",
        "bMPnlO7b+Xtthfk5wGUQAWWUV7NuIAhED4kX2EGzJqc=",
    ),
    (
        "lapis-registry-2026-06",
        "/MmGQHJ5rOUECVsU5Ee/PLTouW8V3TyxGBnPKJT87JA=",
    ),
];

pub(super) fn authenticates_manifest(
    proof: &[u8],
    plugin: &str,
    version: &str,
    size: usize,
    sha256: &str,
) -> bool {
    official_release(proof, plugin, version).is_some_and(|release| {
        release["files"].as_array().is_some_and(|files| {
            let mut matches = files.iter().filter(|file| file["path"] == "manifest.json");
            matches.next().is_some_and(|file| {
                file["size"].as_u64() == Some(size as u64)
                    && file["sha256"].as_str() == Some(sha256)
            }) && matches.next().is_none()
        })
    })
}

pub(super) fn official_release(proof: &[u8], plugin: &str, version: &str) -> Option<Value> {
    let verified = verify(proof, RELEASE_KEYS);
    #[cfg(test)]
    let verified = verified.or_else(|| {
        use ring::signature::{Ed25519KeyPair, KeyPair as _};
        let pair = Ed25519KeyPair::from_seed_unchecked(&[3; 32]).unwrap();
        let key = STANDARD.encode(pair.public_key());
        verify(proof, &[("operation-test", &key)])
    });
    verified.filter(|release| {
        release["schemaVersion"] == 1
            && release["type"] == "lapis.plugin.release"
            && release["channel"] == "official"
            && release["pluginId"] == plugin
            && release["version"] == version
            && release["revoked"].is_null()
    })
}

fn verify(proof: &[u8], keys: &[(&str, &str)]) -> Option<Value> {
    let envelope: Value = serde_json::from_slice(proof).ok()?;
    let signed = envelope.get("signed")?;
    let mut message = String::new();
    canonical_json(signed, &mut message)?;
    for signature in envelope.get("signatures")?.as_array()? {
        if signature["alg"] != "ed25519" {
            continue;
        }
        let Some((_, key)) = keys.iter().find(|(id, _)| signature["keyId"] == *id) else {
            continue;
        };
        let key = STANDARD.decode(key).ok()?;
        let signature = STANDARD.decode(signature["sig"].as_str()?).ok()?;
        UnparsedPublicKey::new(&ED25519, key)
            .verify(message.as_bytes(), &signature)
            .ok()?;
        return Some(signed.clone());
    }
    None
}

/// Match the installer and release tool's UTF-16 key order and JSON numbers.
pub(crate) fn canonical_json(value: &Value, out: &mut String) -> Option<()> {
    match value {
        Value::Array(values) => {
            out.push('[');
            for (i, value) in values.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                canonical_json(value, out)?;
            }
            out.push(']');
        }
        Value::Object(fields) => {
            out.push('{');
            let mut fields: Vec<_> = fields.iter().collect();
            fields.sort_by(|(a, _), (b, _)| a.encode_utf16().cmp(b.encode_utf16()));
            for (i, (key, value)) in fields.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(key).ok()?);
                out.push(':');
                canonical_json(value, out)?;
            }
            out.push('}');
        }
        Value::Number(number) => {
            out.push_str(ryu_js::Buffer::new().format_finite(number.as_f64()?))
        }
        value => out.push_str(&serde_json::to_string(value).ok()?),
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair as _};
    use serde_json::json;

    #[test]
    fn verifies_canonical_json_and_rejects_modified_content() {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[1; 32]).unwrap();
        let key = STANDARD.encode(pair.public_key());
        let keys = [("fixture", key.as_str())];
        let message = "{\"decimal\":1,\"😀\":true,\"\u{e000}\":null}";
        let mut proof = json!({
            "signed": {"\u{e000}": null, "decimal": 1.0, "😀": true},
            "signatures": [{
                "keyId": "fixture", "alg": "ed25519",
                "sig": STANDARD.encode(pair.sign(message.as_bytes())),
            }]
        });
        assert_eq!(
            verify(&serde_json::to_vec(&proof).unwrap(), &keys),
            Some(proof["signed"].clone())
        );
        proof["signed"]["decimal"] = json!(2);
        assert!(verify(&serde_json::to_vec(&proof).unwrap(), &keys).is_none());
    }
}
