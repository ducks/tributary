# Can I get my River identity back?

The check that matters is the **same full member verifying key in the same room**. Record the room owner's full key and your full member key somewhere trusted before you need them. A nickname or an eight-character member ID cannot establish identity. Each room needs its own backup.

## I can still open River in my browser

Keep that browser profile intact. In the working River client look for its room identity export. Save the entire native armored River identity in an encrypted vault, including both marker lines. Do not send it to anyone, including support. If your client offers no safe export, ask River support about that exact version before clearing anything. A gateway login alone does not populate a CLI profile.

Tributary accepts the native format produced by the tested CLI. The web-to-CLI transfer has **not been verified**. Try the copy in an isolated profile and compare keys before relying on it. Never paste a key into a composer, a path prompt or a command.

## I have a room backup

1. Keep your original profile and backup untouched. Choose a fresh, private directory. Verify that the configured CLI and node are the ones you intend to trust. Reads can update River state.
2. Start with `tributary --river-config-dir $fresh`. Approve the displayed profile and endpoint. In an empty profile the Identity view opens automatically. Otherwise press **I**.
3. Press **r**, enter the absolute file path, and press Enter. Import contacts the node and changes that profile. Esc can stop a running operation. Check membership after any interruption before doing anything else.
4. After import, Tributary opens the room and loads its history. Press **Shift+I** to review the restore report. Compare the displayed owner and member keys with your original records. Matching a key embedded in the file only proves consistency with that file. Check room access and history separately. A failed history read may simply mean the node is offline.
5. Repeat for the other rooms in the same new profile. Start with that profile again when you want to use it. Tributary never passes the upstream overwrite flag. If a room already exists, use another fresh directory.

The equivalent commands below use Nushell variables. Replace the example paths and public identifiers first. Keep the backup on an encrypted volume. Use an existing private parent for the new profile.

    let fresh = '/absolute/private/fresh-river'
    let backup = '/absolute/vault/builders.river'
    let member = 'ORIGINAL_FULL_PUBLIC_MEMBER_KEY'
    mkdir $fresh
    chmod 700 $fresh
    tributary --river-config-dir $fresh identity list
    tributary --river-config-dir $fresh identity restore --input $backup --expected-member $member
    tributary --river-config-dir $fresh identity list

## I have an intact CLI profile

Open **I** for the active keys, **l** to list rooms and **b** to export the current room. Enter a new absolute filename outside any Git checkout. **The file is unencrypted. Whoever obtains it may act as you.** Use a directory only you control in an encrypted vault. Export uses a private anonymous file on Linux. An unsupported filesystem will fail closed. A completed export still needs a restore drill.

    let original = '/absolute/private/current-river'
    let owner = 'FULL_PUBLIC_ROOM_OWNER_KEY'
    tributary --river-config-dir $original identity status --room $owner
    tributary --river-config-dir $original identity backup --room $owner --output $backup

An export reminder and the last export indicator last only for this process. They cannot tell you whether the file still exists. Keep your CLI directory private too. River can store signing keys, room secrets and sent DM text there.

## I lost access and never exported anything

Keep any surviving browser and device data intact. Check other working devices and trusted backups. Ask River support about your version and recovery options without sending any credentials. Tributary cannot recreate a key from a nickname, a room address or a gateway token.

If recovery fails, ask a trusted member for a fresh invitation. That gives you a **new identity**, even with the old nickname. If you still share another room, a structured DM invitation can arrive there. Select it and press **a** to review. Check sender, carrier, target prefix and profile. Press **y** only if you recognize the destination. An empty profile has no carrier. Use a trusted River client with a private invitation entry flow for a raw code. The tested CLI exposes raw invitation codes in process arguments.

## What comes back?

A restored identity can use what River still retains for it. Check the current room, then open a DM via **m**, select the member, and press **d**. **R** refreshes the list. Old outgoing messages may show a missing local copy. Drafts, purged or expired content and the old device's sent cache do not travel with an identity. Keep a working original until you have verified the replacement.
