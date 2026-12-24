# Use Edithelp with an AI app

Edithelp comes with an [MCP](https://modelcontextprotocol.io) server. Add it to Claude, ChatGPT, Cursor or another AI app on your computer, and you can ask that app to edit your videos.

1. [Before you start](#before-you-start)
2. Add it to your app: [Claude Desktop](#claude-desktop) · [Claude Code](#claude-code) · [ChatGPT desktop and Codex](#chatgpt-desktop-and-codex) · [Cursor](#cursor) · [VS Code](#vs-code) · [Gemini CLI](#gemini-cli) · [Any other app](#any-other-app)
3. [Try it](#try-it)

Also here: [what it can do](#what-it-can-do), [your files and privacy](#your-files-and-privacy), [if it doesn't work](#if-it-doesnt-work) and [how to remove it](#remove-it).

## Before you start

1. [Install Edithelp](../README.md#install-it), version 0.2.0 or newer. Older versions can't do this.
2. Open Edithelp once. If your computer warns about it, allow it as described there. Until you do, your AI app can't start it either.

You don't need to keep Edithelp open afterwards. There is no account, key or anything else to install.

The steps below use the place where Edithelp is normally installed:

| | |
|---|---|
| **Mac** | `/Applications/Edithelp.app/Contents/MacOS/edithelp` |
| **Windows** | `C:\Users\YOU\AppData\Local\Programs\Edithelp\edithelp.exe` |

On Windows, `YOU` is the name of your user folder. If you put Edithelp somewhere else, use that place instead.

## Claude Desktop

1. In Claude, open **Settings**, then **Developer**, and click **Edit Config**. This shows you a file called `claude_desktop_config.json`.
2. Open that file in a text editor (TextEdit or Notepad will do). If it is empty, or has only `{}`, replace everything in it with this:

   **Mac**

   ```json
   {
     "mcpServers": {
       "edithelp": {
         "command": "/Applications/Edithelp.app/Contents/MacOS/edithelp",
         "args": ["mcp"]
       }
     }
   }
   ```

   **Windows** (change `YOU`, and keep every `\\` double)

   ```json
   {
     "mcpServers": {
       "edithelp": {
         "command": "C:\\Users\\YOU\\AppData\\Local\\Programs\\Edithelp\\edithelp.exe",
         "args": ["mcp"]
       }
     }
   }
   ```

   If the file already has other things in it, keep them. See [adding to a file that isn't empty](#adding-to-a-file-that-isnt-empty).
3. Save the file. Quit Claude completely, not only its window, and open it again.

Now [try it](#try-it).

## Claude Code

**Mac**

```sh
claude mcp add --scope user edithelp -- /Applications/Edithelp.app/Contents/MacOS/edithelp mcp
```

**Windows** (PowerShell)

```powershell
claude mcp add --scope user edithelp -- "$env:LOCALAPPDATA\Programs\Edithelp\edithelp.exe" mcp
```

`--scope user` makes it work in every folder. Start a new session, and type `/mcp` to see that `edithelp` is connected.

## ChatGPT desktop and Codex

The ChatGPT desktop app, the Codex CLI and the Codex editor extension share one list, so adding it once is enough. It doesn't work with ChatGPT in a web browser, which can't start a program on your computer.

**Mac**

```sh
codex mcp add edithelp -- /Applications/Edithelp.app/Contents/MacOS/edithelp mcp
```

**Windows** (PowerShell)

```powershell
codex mcp add edithelp -- "$env:LOCALAPPDATA\Programs\Edithelp\edithelp.exe" mcp
```

No `codex` command? Add this to the file `.codex/config.toml` in your home folder instead, then restart the app:

```toml
[mcp_servers.edithelp]
command = "/Applications/Edithelp.app/Contents/MacOS/edithelp"
args = ["mcp"]
```

On Windows, write the path in single quotes: `command = 'C:\Users\YOU\AppData\Local\Programs\Edithelp\edithelp.exe'`.

## Cursor

**[Add to Cursor on a Mac](https://cursor.com/install-mcp?name=edithelp&config=eyJjb21tYW5kIjoiL0FwcGxpY2F0aW9ucy9FZGl0aGVscC5hcHAvQ29udGVudHMvTWFjT1MvZWRpdGhlbHAiLCJhcmdzIjpbIm1jcCJdfQ%3D%3D)** · **[Add to Cursor on Windows](https://cursor.com/install-mcp?name=edithelp&config=eyJjb21tYW5kIjoiJHtlbnY6TE9DQUxBUFBEQVRBfVxcUHJvZ3JhbXNcXEVkaXRoZWxwXFxlZGl0aGVscC5leGUiLCJhcmdzIjpbIm1jcCJdfQ%3D%3D)**

Cursor opens and asks before it adds anything.

If the link does nothing, put the same text as for [Claude Desktop](#claude-desktop) in the file `.cursor/mcp.json` in your home folder, and restart Cursor.

## VS Code

**[Add to VS Code on a Mac](https://vscode.dev/redirect/mcp/install?name=edithelp&config=%7B%22command%22%3A%22%2FApplications%2FEdithelp.app%2FContents%2FMacOS%2Fedithelp%22%2C%22args%22%3A%5B%22mcp%22%5D%7D)** · **[Add to VS Code on Windows](https://vscode.dev/redirect/mcp/install?name=edithelp&config=%7B%22command%22%3A%22%24%7Benv%3ALOCALAPPDATA%7D%5C%5CPrograms%5C%5CEdithelp%5C%5Cedithelp.exe%22%2C%22args%22%3A%5B%22mcp%22%5D%7D)**

VS Code opens and asks before it adds anything. The tools are then there for Copilot in agent mode.

If the link does nothing, open the Command Palette, run **MCP: Open User Configuration**, and add this. VS Code says `servers` where other apps say `mcpServers`.

```json
{
  "servers": {
    "edithelp": {
      "type": "stdio",
      "command": "/Applications/Edithelp.app/Contents/MacOS/edithelp",
      "args": ["mcp"]
    }
  }
}
```

On Windows, use `"${env:LOCALAPPDATA}\\Programs\\Edithelp\\edithelp.exe"` as the command.

## Gemini CLI

**Mac**

```sh
gemini mcp add --scope user edithelp /Applications/Edithelp.app/Contents/MacOS/edithelp mcp
```

**Windows** (PowerShell)

```powershell
gemini mcp add --scope user edithelp "$env:LOCALAPPDATA\Programs\Edithelp\edithelp.exe" mcp
```

Type `/mcp list` in Gemini to check it. If it says "Disconnected", run `gemini trust` in the folder you are in.

## Any other app

Any app that can start a local MCP server ("stdio") will do. Most use the same text as [Claude Desktop](#claude-desktop), in a file of their own. If the app has a form instead, fill in:

| | |
|---|---|
| **Name** | `edithelp` |
| **Type** | `stdio`, sometimes called "local" or "command" |
| **Command** | the path from [Before you start](#before-you-start) |
| **Arguments** | `mcp` |

Apps that run only in a web browser or on a phone can't use it.

### Adding to a file that isn't empty

There must be only one `mcpServers`. If the file has one already, add `edithelp` inside it, with a comma between the two:

```json
{
  "mcpServers": {
    "something-else": {
      "command": "..."
    },
    "edithelp": {
      "command": "/Applications/Edithelp.app/Contents/MacOS/edithelp",
      "args": ["mcp"]
    }
  }
}
```

If the file has other settings but no `mcpServers`, add the whole `"mcpServers": { ... }` part next to them, again with a comma between.

## Try it

First, see that it is connected:

> Which videos do I have in Edithelp?

Your AI app may ask whether it can use Edithelp, and a Mac may ask whether it can open a folder such as Downloads. Allow both. Then ask for a video:

> Make a Reel from the clips in my Downloads called "beach". Cut the pauses, add a title and some happy music, and save it to my Desktop.

More to ask for:

> In my cake video, add "Wait, what?" where I drop the spoon, and show me how it looks.

> Slow the second clip to half speed and make it smooth.

> Add captions to my latest video. This is what I say: "Hi everyone, today we are making a mango cake."

> Make a square copy of this for a post, small enough for WhatsApp.

Open the video in Edithelp to watch the changes appear, and to finish it yourself.

## What it can do

| | Tools |
|---|---|
| **Find and look** | `list_videos` `find_files` `look_at_file` `get_video` `look` `find_talking` |
| **Start a video** | `create_video` `set_video` `add_media` `add_from_youtube` |
| **Cut and arrange** | `split` `cut_out` `remove_pauses` `move_clip` `freeze_frame` `duplicate` `remove` |
| **Change how it looks** | `edit_clip` `edit_item` |
| **Words** | `add_words` `add_captions` `add_end_card` |
| **Fun and sound** | `add_moment` `add_sound` `search_sounds` `add_online_sound` |
| **Finish** | `export_video` `undo` `wait_for_work` |

You never need these names. Ask in your own words, and the AI picks.

What it can't do:

- **Hear.** It sees the video and knows when somebody talks, but not what they say. Give it the words for captions.
- **Record your voice.** Do that in Edithelp.

## Your files and privacy

- Your original videos and photos are never changed.
- The only files it can replace are finished videos it saved itself.
- Every change is saved at once and can be undone, by you in Edithelp or by the AI.
- If you and the AI change the same video at the same moment, both changes are kept.
- Editing happens on your computer. But the AI can look for videos, photos and sounds there, and the names of the files it finds and the pictures it looks at are sent to the AI app you use.
- It goes online only to search for or download sounds, and for YouTube links. Use only videos you have permission to use.

## If it doesn't work

| What you see | What to do |
|---|---|
| Edithelp isn't in the AI app at all | Quit the AI app completely and open it again. Then check the settings file: a missing comma or bracket is the usual reason. |
| The Edithelp window opens when the AI app starts, and nothing connects | Either Edithelp is older than 0.2.0, or `"args": ["mcp"]` is missing. Update Edithelp, or add it. |
| "Failed to connect", "not found" or "ENOENT" | The path is wrong. Check that Edithelp is in Applications, or on Windows that `YOU` is your user folder and every `\` in a JSON file is written `\\`. |
| It stops at once on a new computer | Open Edithelp yourself once and allow it, as in [Before you start](#before-you-start). |
| It can't find your files | Give it the folder: "look in Documents, in the folder Holiday". On a Mac, check System Settings, Privacy & Security, Files and Folders, and allow your AI app. |
| "Still working on this" | Nothing is wrong. Making a clip smooth, removing a background and saving can take minutes. Ask it to wait for the result. |
| New tools are missing after an update of Edithelp | Restart the AI app. |

**To check Edithelp by itself**, paste this in Terminal on a Mac. It should answer with a line that has `"name":"edithelp"` in it:

```sh
echo '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}' | /Applications/Edithelp.app/Contents/MacOS/edithelp mcp
```

If it does, the problem is in the AI app's settings. Claude Desktop keeps notes about what went wrong in `~/Library/Logs/Claude` on a Mac, and `%APPDATA%\Claude\logs` on Windows.

Still stuck? [Open an issue](https://github.com/vikramcse/edithelp/issues) and say which AI app you use and what it shows.

## Remove it

- **Claude Code:** `claude mcp remove --scope user edithelp`
- **Codex and ChatGPT desktop:** `codex mcp remove edithelp`
- **Gemini CLI:** `gemini mcp remove --scope user edithelp`
- **Other apps:** take the `edithelp` part out of the settings file and restart the app.

Your videos stay in Edithelp.
