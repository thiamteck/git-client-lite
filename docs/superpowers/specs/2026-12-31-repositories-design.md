# Clone, Create, and Manage Remotes

Date: 2026-12-31. The user approved this design.

## Goal

The user can start with a repository, and connect it to servers, without a terminal. The names and places follow IntelliJ.

## Clone

- "Clone..." is in the repository menu and on the start screen.
- The dialog has the URL, the parent folder with "Browse...", and the name of the new folder. The app fills in the name from the URL until the user changes the name.
- The parent folder must exist. The new folder must be missing or empty.
- The app also gets submodules. If Git got the repository but reports an error, the app opens the repository and shows the error. Examples are a missing submodule and a file name that Windows does not allow.
- The user can cancel a clone. The app creates the new folder itself, so it can delete the folder after a cancel or an error.
- A link to another folder does not count as an empty folder, because a delete can then reach other files.
- If the user closes the app during a clone, the app asks first. Then it stops the clone and deletes the folder.
- After an error, the dialog opens again with the same values.
- The windows of Git ask for a password, as for a fetch.

## Create

- "Create Repository..." asks for a folder, runs `git init` in it, and opens it. No file in the folder changes.
- If the folder is already the main folder of a repository, the app only opens it.
- If the folder is inside another repository, the app asks first.

## Remotes

- "Manage Remotes..." in the repository menu shows the name and the URL of each remote. A different URL for a push has its own text.
- "Add..." and "Edit..." open a dialog with the name and the URL. "Remove..." asks first.
- After a new remote or a new URL, the app fetches from it. If the fetch fails, the remote stays.
- "Edit..." changes the name before the URL, because Git can refuse the name. Local branches stay connected after a new name.
- A remote can have several URLs. The app shows and changes only the first one.
- "Remove..." deletes the entry and its remote branches on this computer. The server does not change.
- The list and the errors show `***` in place of a password in a URL.
- A name cannot start with `-`, because Git reads it as an option.
- A name must be different from the other names by more than upper and lower case. A rename from `origin` to `Origin` fails halfway in new versions of Git on Windows.

## Not included

- A shallow clone. It needs one more command to get the rest, and the app cannot edit all commits in it.
- A sign-in to GitHub with a list of repositories.
- Progress in percent.

## Approaches

- One dialog for each task shows all values together. The user approved this.
- Several questions with the present dialog need less code, but the user cannot see all values before the start.
