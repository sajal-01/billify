# Data and backups

Gintee stores business records locally in separate workspaces. Backups, account recovery, and portable exports serve different purposes.

| Artefact | Purpose | Protection and scope |
| --- | --- | --- |
| Workspace backup | Recover or transfer business records | A manual backup can be protected with a passphrase. Automatic backups and unencrypted files rely on device access controls. |
| Account recovery file | Restore access to the local owner account | It does not contain a backup of business records. Anyone with access to the recovery file may be able to reset the local credentials. |
| Portable data export | Retain or review business records outside Gintee | The ZIP contains a manifest and CSV and JSON data. It is unencrypted and is not a restorable workspace backup. |

## Back up and recover

A business restore replaces the selected workspace's records and retains the destination installation's local owner account. The app keeps a safety copy of the existing database as part of its restore process. Business backups and portable exports exclude the local authentication database.

Automatic backups stay on the device. They do not protect against loss of the device or disk unless a separate copy exists. An encrypted backup requires its original passphrase to restore.
