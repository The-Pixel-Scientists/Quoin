# Connecting an assistant

Quoin has no AI built in. If you already use an AI assistant that can connect
to other apps over the Model Context Protocol (MCP), you can let it work with
the documents you have open in Quoin.

The connection is off until you turn it on.

## Before you turn it on

Whatever the assistant reads goes to the company that runs it, under their
terms. Leave the connection off while you have documents open that must stay on
your computer.

## Turn it on

1. Open **Preferences** (Ctrl+,) and find **AI assistant**.
2. Tick **Let an assistant connect to Quoin**.
3. Choose **Copy** and paste the settings into your assistant's own settings
   for MCP servers. Its help pages will say where they go.
4. Restart the assistant if it asks you to.

Keep Quoin open while you use the assistant. It can only reach documents that
are open.

## What it can do

With the first box ticked, the assistant can:

- list the documents you have open
- read their text, outline and Typst source
- see the slots of the document's template, and which are empty
- look at the pages, or take a PDF of them
- see any problems Quoin has found

It cannot change anything unless you also tick **Let it change documents too**.
It can then change words, and add or take out paragraphs, headings and list
items.

- You see each change as it is made.
- Ctrl+Z takes it back.
- Nothing is saved until you save.
- If you are typing in the same place, your typing wins.

## See what it has asked for

**What the assistant has asked for**, in the same part of Preferences, lists
each request since Quoin opened.

## Turn it off

Untick **Let an assistant connect to Quoin**. The connection stops at once.
