# Signing the installers

Unsigned apps make macOS ask for right-click → Open and Windows show SmartScreen's "Run anyway". Signing removes
both. The keys belong to the project owner and live only in GitHub Secrets (Settings → Secrets and variables →
Actions); they are never committed.

## macOS (Developer ID + notarization)

1. Join the Apple Developer Program (developer.apple.com, $99/year).
2. In Certificates, Identifiers & Profiles, create a **Developer ID Application** certificate. Download it, open it
   in Keychain Access, then export it with its private key as a `.p12` file with a password.
3. Make an app-specific password for your Apple Account at account.apple.com (Sign-In and Security).
4. Add these repository secrets:

   | Secret | Value |
   | --- | --- |
   | `APPLE_CERTIFICATE` | the `.p12` file in base64: `base64 -i DeveloperID.p12 \| pbcopy` |
   | `APPLE_CERTIFICATE_PASSWORD` | the password you set when exporting the `.p12` |
   | `APPLE_ID` | your Apple Account email |
   | `APPLE_PASSWORD` | the app-specific password |
   | `APPLE_TEAM_ID` | the Team ID on developer.apple.com → Account → Membership |

The release workflow signs and notarizes both Mac builds as soon as `APPLE_CERTIFICATE` is set. Without it, it
builds unsigned as before.

## Windows

Two routes; pick one and tell the maintainers which, so the release workflow is wired for it.

- **SignPath Foundation** (free for open-source projects): apply at signpath.org. They review the project, then
  sign each release through their GitHub integration.
- **Azure Artifact Signing** (about $10/month): create an Artifact Signing account and certificate profile in Azure,
  and an App Registration allowed to sign. Its secrets are `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`,
  `AZURE_TENANT_ID`, plus the account's endpoint, account name and profile name.
