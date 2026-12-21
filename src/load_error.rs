//! Recupera la clase de los errores de red que el motor entrega como texto.
//!
//! Con el proceso de red aislado, el motor (commit 75b6fbed) pierde por el camino el tipo del
//! error y lo entrega como `LoadError::Other` con el mensaje de `gosub-sonar`. Los prefijos son
//! los de sus `Display`. Cuando el motor conserve el tipo, este módulo sobra.

use gosub_engine::events::{BlockReason, LoadError, TlsFailureKind};

pub fn classify(error: LoadError) -> LoadError {
    let LoadError::Other { message } = &error else {
        return error;
    };
    let Some(detail) = message.strip_prefix("net error: ") else {
        return error;
    };
    let message = detail.to_string();
    if detail.starts_with("connection failed") {
        LoadError::Connect { message }
    } else if detail.starts_with("timeout") {
        LoadError::Timeout { message }
    } else if detail.starts_with("redirect") {
        LoadError::Redirect { message }
    } else if detail.starts_with("cancelled") {
        LoadError::Cancelled { message }
    } else if detail.starts_with("I/O") {
        LoadError::Transfer { message }
    } else if let Some(reason) = detail.strip_prefix("blocked: ") {
        LoadError::Blocked {
            reason: if reason.starts_with("bad port") {
                BlockReason::BadPort
            } else {
                BlockReason::Policy
            },
        }
    } else if let Some(tls) = detail.strip_prefix("tls: ") {
        const KINDS: [(&str, TlsFailureKind); 6] = [
            ("certificate expired", TlsFailureKind::Expired),
            ("certificate not yet valid", TlsFailureKind::NotYetValid),
            ("unknown certificate issuer", TlsFailureKind::UnknownIssuer),
            ("certificate not valid for host name", TlsFailureKind::HostnameMismatch),
            ("certificate revoked", TlsFailureKind::Revoked),
            ("invalid certificate", TlsFailureKind::InvalidCertificate),
        ];
        // `certificate expired (ejemplo.com): detalle`
        let host = tls.split_once('(').and_then(|(_, rest)| rest.split_once(')'));
        let host = host.map_or("", |(host, _)| host);
        let kind = KINDS.into_iter().find(|(prefix, _)| tls.starts_with(prefix));
        LoadError::Tls {
            kind: kind.map_or(TlsFailureKind::Other, |(_, kind)| kind),
            host: host.to_string(),
            fingerprint: None,
            message,
        }
    } else {
        error
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from(message: &str) -> LoadError {
        classify(LoadError::Other {
            message: message.into(),
        })
    }

    /// Mensajes copiados de lo que entrega el motor.
    #[test]
    fn network_messages_get_their_kind_back() {
        assert!(matches!(
            from("net error: connection failed: net.get_with_redirects request failed: dns error"),
            LoadError::Connect { .. }
        ));
        assert!(matches!(
            from("net error: blocked: bad port: http://localhost:1/"),
            LoadError::Blocked {
                reason: BlockReason::BadPort
            }
        ));
        assert!(matches!(
            from("net error: tls: certificate expired (expired.badssl.com): invalid peer certificate"),
            LoadError::Tls { kind: TlsFailureKind::Expired, host, .. } if host == "expired.badssl.com"
        ));
    }

    #[test]
    fn the_rest_is_left_alone() {
        assert!(matches!(from("I/O channel closed"), LoadError::Other { .. }));
        assert!(matches!(from("net error: algo nuevo"), LoadError::Other { .. }));
        let timeout = LoadError::Timeout { message: "x".into() };
        assert_eq!(classify(timeout.clone()), timeout);
    }
}
