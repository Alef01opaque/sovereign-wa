# Sovereign WhatsApp (SovereignWA)
### Microscopic, De-Googled, Rust-Native WhatsApp Client for GrapheneOS Pixel

`SovereignWA` is an ultra-lightweight, surveillance-free WhatsApp companion client engineered for **Google Pixel running GrapheneOS**. It replaces Meta's ~100MB proprietary APK with a clean native app (~10 MB, ~40 MB RAM) running directly on top of `oxidezap/whatsapp-rust`.

---

## 1. GrapheneOS 3-Tier Security Architecture

```
┌────────────────────────────────────────────────────────────────────────┐
│ GOOGLE PIXEL (GrapheneOS)                                              │
│                                                                        │
│ ┌────────────────────────┐  ┌────────────────────────────────────────┐ │
│ │ 1. DAILY PROFILE       │  │ 2. PRIVATE SPACE                       │ │
│ │ (Owner / Main)         │  │ (Your Personal Vault)                  │ │
│ │                        │  │                                        │ │
│ │ • Regular daily apps   │  │ • Banking & Financial apps             │ │
│ │ • Browser, Maps, etc.  │  │ • Private email                        │ │
│ │                        │  │ • SovereignWA (Clean Rust Client)      │ │
│ │ (Casual / Daily use)   │  │   - Zero Meta SDKs                     │ │
│ │                        │  │   - Zero trackers / telemetry          │ │
│ │                        │  │   - Titan M2 hardware-encrypted        │ │
│ └────────────────────────┘  └───────────────────▲────────────────────┘ │
│                                                 │                      │
│ ┌───────────────────────────────────────────────┼────────────────────┐ │
│ │ 3. ISOLATED PROFILE (Graphene User Profile)   │                    │ │
│ │ (Quarantine Cell)                             │                    │ │
│ │                                               │                    │ │
│ │ • Stock WhatsApp ONLY                         │ (1-Time QR Pair)   │ │
│ │ • Zero contacts granted                       │◄───────────────────┘ │
│ │ • Zero files granted                          │                      │
│ │ • "Allow running in background" toggled ON    │                      │
│ │   (keeps 14-day session alive 24/7)           │                      │
│ └───────────────────────────────────────────────┘                      │
└────────────────────────────────────────────────────────────────────────┘
```

1. **Daily Profile (Owner):** Standard daily phone use.
2. **Private Space (Vault):** Banking and sensitive personal apps, plus **SovereignWA** for daily messaging. Sandboxed by Android SELinux so it cannot touch banking data or memory.
3. **Quarantine User Profile:** Hosts official stock WhatsApp with zero permissions. "Allow running in background" is toggled ON to maintain keep-alive pings to Meta servers, permanently eliminating the 14-day expiration timer.

---

## 2. Technical Stack

* **Protocol Engine:** `oxidezap/whatsapp-rust` (pure Rust multi-device WebSocket client with Tokio async runtime).
* **Native Interface:** High-performance JNI boundary mapping native Rust events directly into Android Kotlin flows.
* **Front-End:** Pure Jetpack Compose (Material 3 Dark Theme), de-Googled, targeting Android 15 (API 35).
* **Hardware Security:** Android Keystore integration with Google Pixel's **Titan M2** (`StrongBox`) hardware security module for master key derivation and local AES-256-GCM database encryption.
* **Network Security:** Direct TLS 1.3 to WhatsApp gateways (`c.whatsapp.net`). Cleartext traffic strictly disabled. Zero third-party telemetry, crash reporters, or advertising SDKs.

---

## 3. Headless Cloud Build (Zero Workstation Bloat)

This project strictly adheres to the headless cloud build rule: your workstation never wastes storage on Android Studio or gigabytes of local SDKs.

### Triggering the Build on GitHub Actions:
```bash
# Push project to your GitHub repository
git init
git add .
git commit -m "feat: SovereignWA Rust NDK client"
gh repo create sovereign-wa --private --source=. --push

# The GitHub Actions workflow (.github/workflows/build-apk.yml) triggers automatically.
# Monitor live run:
gh run watch
```

### Downloading the Signed Release APK:
```bash
# Once the cloud build finishes, download the signed APK:
gh run download --name sovereign-wa-release-apk
```

---

## 4. Anonymous Signing & Reproducible Build Spec

Coordinated with `@ghost-engineer`:
- **Deterministic Timestamp:** `SOURCE_DATE_EPOCH=1704067200` (2024-01-01T00:00:00Z) frozen across all tools.
- **Path Remapping:** `--remap-path-prefix` strips all host/runner directories from native `.so` binaries.
- **Anonymous Keystore:** RSA-4096 PKCS#12 container with synthetic `DNAME="CN=Anonymous, OU=Release, O=Sovereign, C=ZZ"` and fixed validity start date.
- **Signature Scheme:** Signed strictly via APK Signature Scheme v2 + v3 (v1 JAR signature disabled to eliminate timestamped `MANIFEST.MF` leakage).
