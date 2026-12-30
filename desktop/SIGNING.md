# Signing the desktop apps

The "Desktop" workflow signs by itself once the values below exist. Until then it builds unsigned apps and says so. Secrets go to GitHub under Settings, Secrets and variables, Actions, "New repository secret". Never put them in a chat, an issue or a file in this repository, and keep a backup of the certificate file and its password.

## macOS

Needs a membership of the [Apple Developer Program](https://developer.apple.com/programs/enroll/) (99 USD a year). A Mac is not needed for the rest. The commands run in Terminal, or in Git Bash on Windows.

1. Make a key and a request:

       openssl genrsa -out bemail-mac.key 2048
       MSYS_NO_PATHCONV=1 openssl req -new -key bemail-mac.key -subj "/CN=beMAIL/C=KE" -out bemail-mac.csr

2. At [Certificates](https://developer.apple.com/account/resources/certificates/add) choose **Developer ID Application**, the G2 intermediary, and upload `bemail-mac.csr`. Download `developerID_application.cer` into the same folder.
3. Put both into one file. It asks for a new password; choose a long one:

       openssl x509 -inform DER -in developerID_application.cer -out bemail-mac.pem
       openssl pkcs12 -export -legacy -inkey bemail-mac.key -in bemail-mac.pem -out bemail-mac.p12
       base64 < bemail-mac.p12 | tr -d '\n' > bemail-mac.txt

   If openssl does not know `-legacy`, leave it out.

4. In [App Store Connect](https://appstoreconnect.apple.com/access/integrations/api), Users and Access, Integrations, make a Team Key with the role Developer. Its `.p8` file can be downloaded only once. It lets Apple check each version ("notarization").
5. Add five repository secrets:

| Secret | Value |
| --- | --- |
| `MACOS_CERTIFICATE` | what is in `bemail-mac.txt` |
| `MACOS_CERTIFICATE_PASSWORD` | the password from step 3 |
| `APPLE_API_KEY` | everything in the `.p8` file |
| `APPLE_API_KEY_ID` | the Key ID beside the key |
| `APPLE_API_ISSUER` | the Issuer ID above the list |

They are used only when publishing, never for pull requests.

## Windows

The Microsoft Store signs what it distributes, and an individual account is free.

1. Open an individual [developer account](https://storedeveloper.microsoft.com/) and prove who you are.
2. In Partner Center, make a new app of the type MSIX and reserve the name.
3. Under Product management, Product identity, find three values and add them as repository **variables** (the tab beside Secrets; they are public):

| Variable | Value |
| --- | --- |
| `STORE_IDENTITY_NAME` | Package/Identity/Name |
| `STORE_PUBLISHER` | Package/Identity/Publisher, starts with `CN=` |
| `STORE_PUBLISHER_NAME` | Package/Properties/PublisherDisplayName |

4. Run the "Desktop" workflow. The run's artifact `store-windows` holds the `.msix` to upload in Partner Center. Without the variables it is only good for testing.

The Store also wants a description, pictures, an age rating and the address of a privacy policy, and asks why the app needs `runFullTrust`: it is an ordinary desktop program.

The `.zip` stays unsigned. Signing it takes a certificate that costs money, and Windows still warns until enough people have used the app. Microsoft's own Artifact Signing is not open to individuals in Kenya.

## Linux

Nothing to sign. `SHA256SUMS.txt` in each release lets people check their download.
