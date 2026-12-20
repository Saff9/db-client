# Code signing and notarization

The release workflow already knows how to sign. What it cannot do is invent a
certificate: trusted signatures require credentials that only you can obtain and
store as GitHub Actions secrets.

Current state:

- Without secrets, releases are **unsigned** and explicitly labelled as such.
- With **valid** secrets configured, new tags produce **signed** installers.
- Invalid or malformed secrets are detected before bundling and ignored; the
  build continues as unsigned instead of failing the whole release.
- Existing unsigned release assets do not become signed retroactively. Re-run the
  release workflow or push a new tag after adding the secrets.

## Windows

Tauri signs the `.exe`, MSI, NSIS installer, and NSIS uninstaller with
`signtool.exe`. The release workflow imports your certificate into the runner's
certificate store and generates `tauri.windows.conf.json` automatically.

### Option A — OV/EV certificate as `.pfx`

This works with certificates that are exportable to a `.pfx` file. Note that
certificates issued after 2023 usually keep the private key on hardware or in a
cloud HSM, so they need Option B instead.

1. Buy a code-signing certificate (OV or EV) from a CA such as DigiCert, Sectigo,
   or SSL.com.
2. Export it as `certificate.pfx` and note the export password.
3. Base64-encode it:

   ```powershell
   certutil -encode certificate.pfx certificate-base64.txt
   ```

4. The secret must be **base64 text**, not the raw `.pfx` file and not PEM text.
   Remove the `BEGIN CERTIFICATE`/`END CERTIFICATE` wrapper lines from
   `certificate-base64.txt`.
5. In the repository, go to **Settings → Secrets and variables → Actions** and
   add:

   | Secret | Value |
   |---|---|
   | `WINDOWS_CERTIFICATE` | Contents of `certificate-base64.txt`, with the `BEGIN/END CERTIFICATE` lines removed |
   | `WINDOWS_CERTIFICATE_PASSWORD` | The `.pfx` export password |

6. Push a new `v*` tag or re-run the Release workflow. The workflow imports the
   certificate, writes the thumbprint into the Windows-specific Tauri config,
   and signs with SHA-256 plus a DigiCert timestamp.

### Option B — hardware-backed / cloud certificate

If your private key cannot leave a token, HSM, or signing service, use Tauri's
`bundle.windows.signCommand` instead of the `.pfx` secrets. Create a committed
`apps/desktop/src-tauri/tauri.windows.conf.json` such as:

```json
{
  "bundle": {
    "windows": {
      "signCommand": {
        "cmd": "signtool.exe",
        "args": ["sign", "/fd", "SHA256", "/tr", "http://timestamp.acs.microsoft.com", "/td", "SHA256", "/a", "%1"]
      }
    }
  }
}
```

Then point `cmd` at your provider's CLI or a PowerShell wrapper that opens a
signing session (Azure Artifact Signing, Azure Key Vault via `relic`, etc.).
`%1` is replaced by Tauri with each file that needs signing.

## macOS

Signing requires a paid Apple Developer Program membership and a **Developer ID
Application** certificate. Notarization is required for that certificate type.

1. Create a **Developer ID Application** certificate in the Apple Developer
   portal and install it in a Mac keychain.
2. In Keychain Access, export the certificate **including its private key** as
   `.p12`, with a password.
3. Base64-encode it:

   ```sh
   openssl base64 -A -in DeveloperID_Application.p12 -out certificate-base64.txt
   ```

   `APPLE_CERTIFICATE` must be this base64 text. Do **not** paste the raw
   `.p12`, a `.cer`, or a `-----BEGIN CERTIFICATE-----` block; the CI log error
   `SecKeychainItemImport: Unable to decode the provided data` means the value
   was not a valid base64-encoded PKCS#12 bundle.
4. Add these repository secrets:

   | Secret | Value |
   |---|---|
   | `APPLE_CERTIFICATE` | Contents of `certificate-base64.txt` |
   | `APPLE_CERTIFICATE_PASSWORD` | The `.p12` export password |
   | `APPLE_SIGNING_IDENTITY` | `Developer ID Application: Your Name (TEAMID)` |

5. Add notarization credentials using **one** of these sets:

   **Apple ID**

   | Secret | Value |
   |---|---|
   | `APPLE_ID` | Apple account email |
   | `APPLE_PASSWORD` | App-specific password, not the account password |
   | `APPLE_TEAM_ID` | Team ID from the Apple Developer membership page |

   **App Store Connect API key (recommended for CI)**

   | Secret | Value |
   |---|---|
   | `APPLE_API_KEY` | Key ID from Users and Access → Integrations |
   | `APPLE_API_ISSUER` | Issuer ID shown above the keys table |
   | `APPLE_API_KEY_P8` | Contents of the downloaded `AuthKey_<key>.p8` file |

6. Push a new `v*` tag or re-run the Release workflow. Tauri imports the
   certificate into a temporary keychain, signs every executable, submits the
   app for notarization, and staples the ticket.

## Linux

Linux `.deb` and AppImage packages do not require code signing for normal
installation. RPM packages can be signed with a GPG key:

| Secret | Value |
|---|---|
| `TAURI_SIGNING_RPM_KEY` | Full ASCII-armored **private** key, including `-----BEGIN PGP PRIVATE KEY BLOCK-----` and `-----END PGP PRIVATE KEY BLOCK-----` |
| `TAURI_SIGNING_RPM_KEY_PASSPHRASE` | Key passphrase, if any |

Export the exact secret value with:

```sh
gpg --armor --export-secret-keys YOUR_KEY_ID
```

The error `failed to parse bytes as ascii armored key` means the secret was a
public key, a base64 string, or plain text instead of this armored private key.

## Verify a signed build

Windows:

```powershell
signtool verify /pa /v QueryForge_0.1.7_x64-setup.exe
Get-AuthenticodeSignature QueryForge_0.1.7_x64-setup.exe | Format-List
```

macOS:

```sh
codesign --verify --deep --strict --verbose=2 QueryForge.app
spctl --assess --type execute --verbose QueryForge.app
xcrun stapler validate QueryForge.app
```

Windows SmartScreen may still warn until the signing certificate builds
reputation. Submitting the final binary through Microsoft's submission portal
can speed that up.

## Never commit signing material

Certificates, `.p12`/`.pfx` files, `.p8` keys, and passwords belong in GitHub
Actions secrets only. The generated `tauri.windows.conf.json` in CI contains a
public certificate thumbprint, not a private key, and is never committed.
