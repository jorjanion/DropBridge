use local_ip_address::local_ip;
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use tracing::{error, info};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DiscoveredPeer {
    pub fullname: String,
    pub device_name: String,
    pub ip: String,
    pub port: u16,
    pub version: String,
}

pub type PeerList = Arc<RwLock<Vec<DiscoveredPeer>>>;

pub struct MdnsResponder {
    daemon: ServiceDaemon,
    service_fullname: String,
    peers: PeerList,
}

impl MdnsResponder {
    pub const SERVICE_TYPE: &'static str = "_dropbridge._tcp.local.";

    pub fn empty_peers() -> PeerList {
        Arc::new(RwLock::new(Vec::new()))
    }

    pub fn peers(&self) -> PeerList {
        self.peers.clone()
    }

    pub fn upsert_peer(peers: &PeerList, peer: DiscoveredPeer) {
        let mut guard = peers.write().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.iter_mut().find(|p| p.fullname == peer.fullname) {
            *existing = peer;
        } else {
            guard.push(peer);
        }
        guard.sort_by(|a, b| a.device_name.cmp(&b.device_name).then_with(|| a.ip.cmp(&b.ip)));
    }

    pub fn remove_peer(peers: &PeerList, fullname: &str) {
        let mut guard = peers.write().unwrap_or_else(|e| e.into_inner());
        guard.retain(|p| p.fullname != fullname);
    }

    /// Starts advertising the DropBridge service on the local network and discovering peers
    pub fn start(
        device_name: &str,
        port: u16,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let daemon = ServiceDaemon::new()?;
        let my_ip = local_ip()?;

        let clean_name = sanitize_filename::sanitize(device_name);
        let clean_name = if clean_name.is_empty() {
            "PC".to_string()
        } else {
            clean_name
        };

        let instance_name = format!("DropBridge-{}", clean_name);
        let host_name = format!("{}.local.", clean_name.to_lowercase().replace(' ', "-"));

        let mut properties = HashMap::new();
        properties.insert("version".to_string(), env!("CARGO_PKG_VERSION").to_string());
        properties.insert("device_name".to_string(), device_name.to_string());
        properties.insert("port".to_string(), port.to_string());

        let service_info = ServiceInfo::new(
            Self::SERVICE_TYPE,
            &instance_name,
            &host_name,
            my_ip,
            port,
            properties,
        )?;

        let fullname = service_info.get_fullname().to_string();
        daemon.register(service_info)?;

        info!(
            "mDNS Service registered: {} at {}:{} ({})",
            fullname, my_ip, port, host_name
        );

        let peers = Self::empty_peers();
        if let Ok(browse_rx) = daemon.browse(Self::SERVICE_TYPE) {
            let peers_bg = peers.clone();
            let self_fullname = fullname.clone();
            std::thread::spawn(move || {
                while let Ok(event) = browse_rx.recv() {
                    match event {
                        ServiceEvent::ServiceResolved(resolved) => {
                            let resolved_fullname = resolved.get_fullname().to_string();
                            if resolved_fullname == self_fullname {
                                continue;
                            }
                            let ip_opt = resolved
                                .get_addresses_v4()
                                .into_iter()
                                .find(|ip| !ip.is_loopback() && !ip.is_unspecified())
                                .map(|ip| ip.to_string());
                            let Some(ip) = ip_opt else {
                                continue;
                            };
                            let fallback_name = resolved_fullname
                                .split('.')
                                .next()
                                .unwrap_or("Drop Bridge")
                                .strip_prefix("DropBridge-")
                                .unwrap_or("Drop Bridge")
                                .to_string();
                            let dev_name = resolved
                                .get_property_val_str("device_name")
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(ToString::to_string)
                                .unwrap_or(fallback_name);
                            let version = resolved
                                .get_property_val_str("version")
                                .unwrap_or("")
                                .to_string();
                            Self::upsert_peer(
                                &peers_bg,
                                DiscoveredPeer {
                                    fullname: resolved_fullname,
                                    device_name: dev_name,
                                    ip,
                                    port: resolved.get_port(),
                                    version,
                                },
                            );
                        }
                        ServiceEvent::ServiceRemoved(_, removed_fullname) => {
                            Self::remove_peer(&peers_bg, &removed_fullname);
                        }
                        _ => {}
                    }
                }
            });
        }

        Ok(Self {
            daemon,
            service_fullname: fullname,
            peers,
        })
    }

    /// Stops advertising the service on shutdown
    pub fn stop(&self) {
        if let Err(e) = self.daemon.unregister(&self.service_fullname) {
            error!("Failed to unregister mDNS service: {}", e);
        } else {
            info!("mDNS Service unregistered successfully");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_discovered_peer_upsert_and_removal() {
        let peers = MdnsResponder::empty_peers();
        MdnsResponder::upsert_peer(
            &peers,
            DiscoveredPeer {
                fullname: "DropBridge-Laptop._dropbridge._tcp.local.".to_string(),
                device_name: "Laptop".to_string(),
                ip: "192.168.1.20".to_string(),
                port: 53317,
                version: "1.5.0".to_string(),
            },
        );
        MdnsResponder::upsert_peer(
            &peers,
            DiscoveredPeer {
                fullname: "DropBridge-Desktop._dropbridge._tcp.local.".to_string(),
                device_name: "Desktop".to_string(),
                ip: "192.168.1.10".to_string(),
                port: 53317,
                version: "1.5.0".to_string(),
            },
        );

        {
            let guard = peers.read().unwrap();
            assert_eq!(guard.len(), 2);
            assert_eq!(guard[0].device_name, "Desktop");
            assert_eq!(guard[1].device_name, "Laptop");
        }

        // Update existing peer IP
        MdnsResponder::upsert_peer(
            &peers,
            DiscoveredPeer {
                fullname: "DropBridge-Laptop._dropbridge._tcp.local.".to_string(),
                device_name: "Laptop".to_string(),
                ip: "192.168.1.25".to_string(),
                port: 53317,
                version: "1.5.0".to_string(),
            },
        );
        {
            let guard = peers.read().unwrap();
            assert_eq!(guard.len(), 2);
            assert_eq!(guard[1].ip, "192.168.1.25");
        }

        MdnsResponder::remove_peer(&peers, "DropBridge-Desktop._dropbridge._tcp.local.");
        {
            let guard = peers.read().unwrap();
            assert_eq!(guard.len(), 1);
            assert_eq!(guard[0].device_name, "Laptop");
        }
    }
}
