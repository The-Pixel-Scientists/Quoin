# Versions

A version is a copy of the whole document at one moment, with a note on what
changed. You can look back through them and go back to any one.

Quoin keeps no versions until you ask it to.

## Save a version

1. Choose **Versions** at the top.
2. The first time, choose **Save the first version**. Quoin tells you how many
   files that takes in.
3. After that, say what changed if you want to, and choose **Save version**.

Tick **Save a version every time I save this document** to have it done for you.
When Quoin saves by itself, it does so as you leave the window or close the document.

## See what changed

Choose **What changed since** beside a version. Quoin shows the document's pages
with added words underlined in blue and removed words struck through in red, and
lists every change beside them. **Save as PDF** keeps a copy to send to someone.

The document itself is not touched. Removed words take up room, so the marked
pages run longer than the document does.

## Go back to one

Choose **Go back to this** beside the version. If anything has changed since
the last version, Quoin saves that first, so going back never loses work. If
something stops it part way, such as a full disk, Quoin puts the document back
as it was and says why.

## Where they are kept

Versions stay on your computer, in the document's folder. They are git commits,
so anyone who uses git can work with them in the usual way. You do not need to
have git, or to know it.

Quoin keeps every file exactly as it is, line endings included. In a git
repository you made elsewhere, it follows that repository's own rules for line
endings, as your git program does.

A folder that holds everything, such as your home folder or Downloads, cannot
have versions, even if it is already a git repository. Give the document a
folder of its own with **Save As** first.

If the folder is lost, its versions are lost with it, unless you publish them.

## Publish them

Publishing sends a copy of your versions somewhere else, to fall back on or to
work on with other people.

1. Make an empty repository on a git website, such as GitHub, GitLab or
   Codeberg, or an empty folder that you share.
2. In **Versions**, choose **Set up publishing** and paste its address.
3. For a website, give an access token. The website's help pages will say how to
   make one. Quoin keeps it in your computer's own password store.
4. Choose **Publish**.

Publishing sends every version, with its note and the name on it. Anyone who can
open the repository can read them all, including anything you have since taken
out. Check who can open it before you publish.

After that, choose **Publish** whenever you have new versions to send, and
**Bring in new versions** for those that other people have sent. Changes in
different places are joined for you, and so are comments.

If you and someone else changed the same words, your document stays as it was
and **Choose what to keep** appears. It shows both texts for each place. Keep
yours, theirs or both, then choose **Bring them in**. You can leave it and come
back; nothing changes until you finish.

If one of you renamed a file and the other changed it, the changes go into the
file under its new name.

## Open one that is published

To carry on with a published document on another computer, or to join someone
else in theirs:

1. Choose **Open Published** in the **File** menu.
2. Paste the address it was published to. If it is private, give an access
   token for that website too.
3. Choose where to keep it. Quoin makes the folder, or fills an empty one, and
   never writes into a folder that has files in it.

A long document can take a few minutes. You can close the dialog and carry on
with what you have open; Quoin tells you when the copy is ready.

The copy comes with every version. **Publish** and **Bring in new versions** use
the same address from then on.
