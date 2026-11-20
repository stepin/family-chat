# Family guide

Family Chat is a family chat on a server that someone in your family (the administrator) runs. Messages are
encrypted on the phone, so even the server does not know what you write. The app opens in the browser and installs
on the phone's home screen like a normal app. No phone number and no app store are needed.

The app speaks English and Russian: it follows the language of the phone, and you can choose one in “Settings”,
“Language”. Button names below are the English ones.

## Joining by invitation

The administrator sends a link or shows a QR code. An invitation works for one person for 7 days and only once: if
somebody already opened the link and joined, ask for a new one.

1. Open the link in **Safari** (iPhone) or **Chrome** (Android). If it opened inside a messenger, the app cannot be
   installed there: press "⋯" or "⋮" and choose "Open in browser".
2. Install the app on the home screen (steps below).
3. Enter your name as relatives will see it, for example "Mum" or "Grandpa Kolya".
4. Write down the 24 recovery words (section below).

Then the chat with the person who invited you opens.

## iPhone: Add to Home Screen

On iPhone the chat lives in the app on the home screen, not in a Safari tab. Only such an app may show
notifications (iOS 16.4 or newer is required). So the order is:

1. On the invitation page press “Copy invitation”.
2. Press Share at the bottom of Safari (a square with an arrow up).
3. Choose "Add to Home Screen". If you do not see it, scroll the list down. Press "Add".
4. Open Family Chat from the home screen and press “Paste invitation”.

The home screen app has its own storage: what you did in the Safari tab does not carry over.

## Android

Chrome offers "Install app". If there is no button: menu "⋮", then "Install app" or "Add to Home screen". You can
also continue in the browser without installing, but the installed app is handier and delivers notifications more
reliably.

## On a computer

Open the invitation link in Chrome, Edge, Firefox or Safari. The app works in a tab; Chrome and Edge can install it
as a separate window.

## The 24 recovery words

When you join, the app shows 24 words. They replace a password: with them you get back into the family on a new
phone.

- Write them on paper and keep them at home. The app asks for three of the words to check what you wrote.
- Never show or send them to anyone. Whoever has these words can write in your name.
- The words are English: that makes them easy to write down without mistakes.
- You can see them again under “Settings”, “Recovery words”.

Without these words, after losing your phone you start from scratch and relatives see you as a new person.

## Notifications

The app offers “Turn on notifications”; the same is under “Settings”, “Notifications”. On
iPhone they work only in the app on the home screen. A notification shows who the message is from or which group
it is in, but not its text: the app takes the name from the phone's own storage, it does not travel through the
server or the push services.

If notifications do not arrive, see the [FAQ](FAQ.md#notifications-do-not-arrive).

## A second device or a new phone

You can sign in on another phone, tablet or computer with the same 24 words:

1. Open the family server address (or an invitation link) and press “Restore with my words”.
2. Paste the invitation link or the server address, then enter the 24 words.

The server sends the history of the retention period (usually 90 days). Older history moves with an archive file
from the old device (below). With the same words you are the same person for your relatives: your key fingerprint
does not change.

## What happens after 90 days

The server keeps messages and files for at most the retention period (usually 90 days; the administrator may choose
less) and then deletes them. Your devices keep everything: all history a device received lives on it.

So a new phone without an archive has only the last 90 days. If a chat says that messages before some date were
already deleted from the server, only an archive from another device brings them back.

## Message archive

The archive is one encrypted file with all history of this device, optionally with photos and files.

- **Save:** “Settings”, “Storage and archive”, “Create archive”,
  then save or share the file. Keep it where you will not lose it: on a computer, a USB stick, your own cloud.
- **Move to a new device:** first sign in with the recovery words, then press “Choose archive file” on the same screen. Messages already known are skipped, there are no duplicates.
- Only the same identity, that is the same 24 words, can open the archive.

The app reminds you to save an archive every 30 days, and more often when the browser has not promised to keep the
app's data: this happens when the phone is low on space or the app is not installed on the home screen.

## Several families

One app can be in several families, each with its own address: “Settings”, “Families on this device”, “Add family”.
One server can hold several families: the root family then has the server's own address and the others an address
like `https://chat.example.org/f/…`; another family on the same server opens by its own invitation link. You can
join with the same identity (one set of words for all families) or a separate one (own words per family). Families
never mix, and data of one family never goes to another family's address.

If the app is already on the device, add the second family inside it (“Add family” or the invitation link) rather
than installing a second icon: then all families are in one app.

Notifications come from every family of one server; from families on different servers only from one (that is how
browsers work), the others receive messages while the app is open. With several families on the device a
notification starts with the family's name: “Ivanovs · Mom”. Turning notifications on in one family turns them on
for the other families of the same server too; turning them off works for each family separately.

Whoever has the server admin code (the server owner gives it) can create a new family: “Set up for my family” on
the first screen, or “Add family”, “I am an administrator: a new family”.

## If the phone is lost or someone saw the words

Until you act, the lost phone stays connected to the family. Revoke your key:

- from another device: “Settings”, “Security”, “Revoke identity”;
- without a device: on the sign-in screen press “Restore with my words”, then “Lost your phone? Revoke your key with your words”.

After revoking, all your devices in this family are disconnected for good, these words no longer sign in, and you
can come back only with a new invitation, as a new person. History on the devices stays readable. You can also ask
the administrator to disconnect you from the family.

## Checking keys

Each person has a key fingerprint: 30 digits in six groups of five, in “Contact” and “My profile”. Compare them with a relative in person or by phone and mark them as checked. If a relative's key changed
(for example, they started over on a new phone), the app warns you: call them and compare the fingerprint before
writing anything private.

If a relative started over without the words, the family sees two identities of them. You can link them in their
contact: “This is the same person as…”. The link is visible only on your device; old
and new history show as one conversation.

## Language, appearance, gender

- **Language**: the app speaks English and Russian. By default it follows the phone's language; in “Settings”,
  “Language” you can pick «Русский» or “English”. Notifications come in the same language.
- **Appearance**: “Settings”, “Appearance”. Theme (same as the system, light or dark), color, text size in chats,
  message corners and chat background. These settings apply to this device only; “Reset” puts everything back.
- **Gender** (M or F) is chosen next to your name when you join, and in “My profile”. Russian needs it to word
  messages about you correctly (“created the group” has a male and a female form). Everyone in the family and the
  server can see it, like your name.
- **Emoji**: the emoji you pick always goes into the message field where the cursor is and is not sent by itself.
  Send it like any text. On a phone the keyboard does not open, so you can pick several emoji in a row.

## Good to know

- **Search** looks only through messages on this device; the query goes nowhere.
- **A place** is sent as coordinates, the app loads no map. "Open in maps" hands the coordinates to the map service
  you open.
- **Photos** are made smaller before sending. “Send original” sends the file as is, including
  the location and time of shooting inside it.
- **Telegram sticker sets** can be added by their link `https://t.me/addstickers/…` (“Settings”, “Sticker packs”,
  “Telegram link”) when the server owner turned this on; video stickers are not supported yet.
- **Stickers** are stored on the family server without encryption: everybody in the family and whoever runs the
  server can see them. Do not make stickers from private photos.
- **A new group member** sees the group history still on the server. The group owner can add someone "without the
  earlier history".
- If the administrator disconnected you from the family, history on the device stays readable, but you cannot
  write to this family.
- **An AI assistant** can be a member of the family or help one of your relatives write. The profile of such a member
  carries a note: the family's server and the assistant itself can read your chat with them. You can connect an
  assistant to yourself under "Settings", "AI assistants"; the app first explains what that means.
- **A webhook** is a member of a group that a program writes as: a smart home saying that the laundry is done, for
  example. It is marked "webhook" in the member list. The family's server can read a group that has a webhook, and
  the group's info says so. The owner of the group creates a webhook: "Group info", "Webhooks"
  ([more](WEBHOOKS.md)).

How the protection works and what it does not promise: [Security](SECURITY-MODEL.md).
