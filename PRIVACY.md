# Privacy policy of Git Client Lite

Last change: 2027-01-02. This policy applies to all versions of the app.

Git Client Lite does not collect personal data. The author of the app gets no data from it. The app has no account, no advertisements, no usage statistics, no crash reports, and no update check.

## What the app reads

The app shows the Git repositories that you open. They contain file contents, branch names, and commits with the names, email addresses, and messages of their authors. The app reads this data on your computer, to show it to you and to do the Git actions that you select.

## What the app stores

The app stores one file of its own, `%APPDATA%\git-client-lite\state.txt`. It contains:

- the size of the window and its parts
- your choices in the app, such as the folder tree and the theme
- the paths of the last 10 repositories that you opened
- from version 0.11.0, your agreement to send changes to Claude Code, if you gave it

The uninstaller does not delete this file. You can delete it at any time.

From version 0.7.0, the app can store a second file, `git-client-lite.txt`, in the `.git` folder of a repository. It exists only if you use changelists, favorite branches, or the sign-off line there, or if you change the protected branches. It contains:

- the names of your changelists, which one is active, and the paths of the files in them
- line numbers and hashes of changed blocks, and the Git ID of the committed file, but no content of files
- the names of branches with a star, or from which you removed it
- your choice for the sign-off line
- from version 0.8.0, the names of the protected branches, if you change them

From version 0.9.0, the worktrees of a repository share one file for the branches and the sign-off line. It is in the `.git` folder of the main folder. Each worktree has its own file for its changelists.

Git does not commit these files, and they stay on your computer. You can delete them at any time.

If you commit, Git stores your message, your name, and your email address in your repository. Git takes the name and the email address from your Git configuration. The app has no second copy of your messages. The list of earlier messages comes from the repository.

If you create a patch, the app writes it to the file that you select, or to the clipboard of Windows. The patch of a commit contains the name and the email address of its author. The app reads the clipboard only when you select "Apply Patch from Clipboard", or when you paste.

If you select the right-click entry during the install, the installer adds it to the Windows registry. The uninstaller removes it.

## What leaves your computer

The app itself does not connect to the internet. It runs the Git program that is installed on your computer. If you ask for a commit message, it also runs Claude Code.

Git connects to the servers of your repositories when you start an action that needs them, such as clone, fetch, pull, or push. A push sends your commits to the server that you selected. This includes the name and the email address in each commit. The privacy policy of that server then applies to this data.

Git and its credential helper do the sign-in. The app does not store your passwords or access tokens. If you put a password into the address of a remote, Git stores it in the configuration of that repository.

From version 0.11.0, the app can ask Claude Code for a commit message. This needs the program Claude Code on your computer, and your own sign-in there. The app starts it only when you click the button for it. Before the first time, the app asks for your agreement.

Claude Code then sends this data to its AI provider:

- the checked changes, with the paths of the files. Long changes can be cut.
- if "Amend" is on, also the changes of the last commit
- the name of the branch
- the subjects of up to 15 earlier commits. A subject is the first paragraph of the message.

The app does not send the names or email addresses of authors as separate data. But if a change or a message contains them, they are part of it. The same applies to passwords in your changes, so look at your changes first. The terms and the privacy policy of your AI provider apply to this data. The app never sees your sign-in data for Claude Code.

With the setting "File list", the app writes these changes to a temporary folder for a few seconds. It deletes the folder after the answer.

## Questions and changes

For a question, open an [issue on GitHub](https://github.com/thiamteck/git-client-lite/issues). Issues are public, so do not write private data there.

If the app handles data in a different way in a later version, this page changes too. The [history of this page](https://github.com/thiamteck/git-client-lite/commits/main/PRIVACY.md) shows each change.
