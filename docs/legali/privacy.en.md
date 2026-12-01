# Look Ahead Privacy Policy

Last updated: [TO COMPLETE: publication date]

This policy explains what data the Look Ahead apps (for Windows and Android) collect, why,
where it goes and how you can control it. It follows the EU General Data Protection Regulation
(GDPR, Regulation (EU) 2016/679) and the Italian Privacy Code (Legislative Decree 196/2003).
If this English text and the [Italian version](privacy.it.md) differ, the Italian version
prevails.

In short:

- Look Ahead works **without an account**: your solves stay on your device.
- If you create an account (with email and password or with Google), your data is copied to our
  server only to sync it between your devices. No other user can see it.
- No ads, no usage analytics, no profiling, no selling of data.
- You can export your data and delete your account from the app at any time.

## 1. Who the controller is

[TO COMPLETE: full name], [TO COMPLETE: city], Italy.
Contact for anything about privacy: [TO COMPLETE: dedicated email address].

Look Ahead is a free personal project. There is no data protection officer (DPO) because the
law does not require one for processing of this size.

## 2. Without an account: what stays on your device and local hardware

If you use Look Ahead without an account, times, scrambles, sessions, statistics, settings and
profile are stored only on your device (in a local database). We do not receive them.

Some features still use the internet or your device's hardware:

- **Update check (Windows app):** the app queries GitHub's public API
  (`https://github.com/albertocammilli/LookAhead`) to check whether a newer release is available
  (automatically on startup if enabled, or manually under Settings → Updates). GitHub receives
  your IP address and the app version, as with any web request; it receives none of your solves
  or account data. When downloading an installer update, the app verifies its SHA-256 hash
  before launching it. The
  [GitHub privacy statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement)
  applies.
- **Microphone / audio input (only if you turn on Stackmat):** the timer's signal arrives as
  audio. It is decoded in real time on your device and discarded immediately: it is never
  recorded, saved or sent.
- **Profile photo and gallery (Android app):** to pick a profile photo, the app uses the
  system Android Photo Picker, so it can access only the single image you choose and never
  requests broad storage or gallery read permissions. Exporting the profile summary card as PNG
  writes the generated image to `Pictures/Look Ahead` via the system `MediaStore` API.
- **Vibration / haptic feedback (Android app):** handled entirely on your device (respecting
  system haptic settings and the in-app toggle); it collects or sends no data.
- **WCA profile link:** if you enter your WCA ID and open the link, the World Cube Association
  website opens in your browser, under its own privacy policy.

## 3. With an account: what data we process

| Category | Data |
|---|---|
| Account (email & password) | email address; password, stored only as a cryptographic hash (bcrypt) that nobody, including us, can read; 6-digit verification codes sent by email |
| Account (Google Sign-In) | if you choose "Continue with Google", Google OAuth identifier, email address and basic profile metadata received via Google OAuth 2.0 |
| Profile | display name, bio, WCA ID, main event and main cube, record showcase, algorithms, profile picture (if you upload one) |
| Practice | sessions, times, penalties, scrambles, date and time of each solve, comments, Algorithm trainer cases, reconstructions, goals, simulated competition rounds, synced settings |
| Technical data | IP address, client type, date and time of sign-ins and requests, collected in server logs |

### Google Sign-In (OAuth 2.0 + PKCE)

Signing in with Google is optional. When you tap or click "Continue with Google", the app opens
the authentication page in your system browser (Chrome Custom Tabs on Android returning to
`lookahead://callback`, or your default browser on Windows returning to a temporary local
callback on `127.0.0.1`) using OAuth 2.0 with PKCE (the secret code verifier never leaves your
device).

Google LLC processes the authentication request under the
[Google Privacy Policy](https://policies.google.com/privacy). Supabase receives your Google
account identifier, email address and basic profile metadata required to create and authenticate
your Look Ahead account; the app stores and displays only your email address and internal user ID.

### Secure local storage on your device

- **Windows app:** the refresh token, email address and user ID are stored in Windows Credential
  Manager; short-lived access tokens stay in memory only.
- **Android app:** session tokens and any temporary PKCE verifier are encrypted with
  AES-256-GCM using a key protected in **Android Keystore** and saved in private storage
  excluded from system backups (`noBackupFilesDir`).

We do not process special categories of data (health, opinions and so on) and we do not ask
for your age, phone number or address. Please do not write other people's personal data in the
free-text fields (bio, comments).

## 4. Why we process it and on what legal basis

| Purpose | Legal basis (Art. 6 GDPR) |
|---|---|
| Creating and running your account (via email or Google Sign-In), syncing your data between your devices, password recovery | performance of a contract, namely the [Terms of Use](terms.en.md) (Art. 6(1)(b)) |
| Sending the emails the service needs (verification and recovery codes, important account notices) | performance of a contract (Art. 6(1)(b)) |
| Protecting the service from abuse and attacks, fixing errors (technical logs) | legitimate interest (Art. 6(1)(f)) |
| Responding to requests from authorities | legal obligation (Art. 6(1)(c)) |

We do not send newsletters or promotional emails. If we ever do, it will be only with your
explicit, separate and revocable consent.

No decision about you is made by automated means.

## 5. Who processes data on our behalf, and where it is

- **Supabase Inc.** (database, authentication, image storage). Data is hosted in the
  [TO COMPLETE: Supabase project region, e.g. "eu-central-1, Frankfurt (Germany)"] region.
  Supabase acts as a processor under its data processing agreement (DPA) and in turn uses
  infrastructure providers such as Amazon Web Services.
- **[TO COMPLETE: email delivery service, e.g. Resend, Brevo, Amazon SES]** to send
  verification and recovery codes.
- **Google LLC**, solely for the authentication flow when you voluntarily choose to sign in
  with "Continue with Google" ([Google Privacy Policy](https://policies.google.com/privacy)).

Supabase (and Google LLC, for Google Sign-In) are US companies: some data (for example for
OAuth authentication, technical support or security) may be processed in or accessible from the
United States. These transfers rely on the EU-US Data Privacy Framework, where the provider is
certified, and on the standard contractual clauses approved by the European Commission
(Art. 46 GDPR).

We do not sell, rent or share your data with anyone else.

## 6. How long we keep it

- **Account and practice data:** as long as the account exists.
- **Solves and sessions you delete:** the content of a deleted solve (`scramble`, `comment`,
  `recon`, `case_id`, `raw`) and of a deleted session (`name`, `training_cases`) is scrubbed at
  once on the server upon deletion. Only a tombstone with an anonymous identifier (UUID) and the
  deletion timestamp remains so your other devices know to remove them. Everything is erased
  when you delete your account.
- **Account deletion:** from the app (account page → Delete account) you immediately delete
  the account, profile, picture and all synced data. The provider's automatic backups are
  overwritten within [TO COMPLETE: e.g. 7 days].
- **Technical logs:** for the time set by the provider, normally [TO COMPLETE: e.g. at most 7
  days].
- **Emails you send us:** as long as needed to answer, then at most [TO COMPLETE: e.g. 12
  months].

Data stored on your device stays there until you delete it or uninstall the app; deleting the
account does not touch it.

## 7. Security

Communication with the server is encrypted (HTTPS/TLS). Each account can read and write only its
own data (database Row Level Security and active-user verification in sync RPCs). Passwords are
never stored in plain text. Profile pictures are kept in private storage that cannot be reached
through a public link. On devices, session tokens are protected with Windows Credential Manager
on Windows and Android Keystore (AES-256-GCM) on Android.

No system is one hundred percent secure. If a data breach puts your rights at risk, we will
notify the Italian Data Protection Authority within 72 hours and, where the law requires it,
you as well.

Use a strong password you don't use anywhere else.

## 8. Children

To create an account you must be at least **14 years old** (the minimum age for online
services in Italy, Art. 2-quinquies of the Italian Privacy Code) or the minimum age in your
country, if higher. If you are younger, you can use Look Ahead without an account, with every
feature except sync.

If you are a parent and believe your child under 14 has created an account, write to us and
we will delete it.

## 9. Your rights

You can ask us at any time, free of charge:

- to **access** your data and get a copy (Art. 15);
- to **correct** it (Art. 16): most of it can be edited directly in the app;
- to **erase** it (Art. 17): you can do this yourself by deleting the account in the app;
- to **restrict** processing (Art. 18);
- to **receive it in a machine-readable format** (portability, Art. 20): "Export a backup" on
  Windows already lets you do this yourself;
- to **object** to processing based on legitimate interest (Art. 21).

Write to [TO COMPLETE: dedicated email address]. We answer within one month. We may ask you to
write from the account's email address, to be sure it is you.

You also have the right to lodge a complaint with the Italian **Garante per la protezione dei
dati personali** ([garanteprivacy.it](https://www.garanteprivacy.it)) or with the authority of
the country you live in.

## 10. Changes

If we change this policy we update the date at the top. If the change is significant (for
example new data collected, profiles visible to other users, a new provider), we tell you in
the app or by email before it takes effect.
