"use client";

export interface SlashCommand {
  name: string;
  args?: string;
  description: string;
  group: "Music" | "Discord music" | "Rooms" | "D&D" | "Hoffle" | "Bots";
  /** Needs the caller to be sitting in a voice channel. */
  voice?: boolean;
}

/**
 * Everything typing "/" offers, covering both bots' command sets.
 *
 * The split matters: "Music" runs in your Huddle voice room, "Discord music"
 * reaches the same bot but drives its Discord voice connection, because those
 * features live in its ffmpeg pipeline and have nowhere to happen here.
 */
export const SLASH_COMMANDS: SlashCommand[] = [
  // ---- Huddle voice playback ----
  {
    name: "play",
    args: "<song name or URL>",
    description: "Play in your voice channel, or add to the queue",
    group: "Music",
    voice: true,
  },
  {
    name: "playnext",
    args: "<song name or URL>",
    description: "Queue something as the next track",
    group: "Music",
    voice: true,
  },
  {
    name: "album",
    args: "<album name>",
    description: "Queue a whole album, in album order",
    group: "Music",
    voice: true,
  },
  { name: "pause", description: "Pause playback", group: "Music", voice: true },
  { name: "resume", description: "Resume playback", group: "Music", voice: true },
  { name: "skip", description: "Skip to the next track", group: "Music", voice: true },
  {
    name: "skipto",
    args: "<queue position>",
    description: "Jump straight to a queued track",
    group: "Music",
    voice: true,
  },
  {
    name: "stop",
    description: "Stop and clear the queue",
    group: "Music",
    voice: true,
  },
  {
    name: "disconnect",
    description: "Send the music bot away",
    group: "Music",
    voice: true,
  },
  {
    name: "seek",
    args: "<1:30>",
    description: "Jump to a position in the track",
    group: "Music",
    voice: true,
  },
  {
    name: "forward",
    args: "[seconds]",
    description: "Jump forward, 15 seconds by default",
    group: "Music",
    voice: true,
  },
  {
    name: "rewind",
    args: "[seconds]",
    description: "Jump back, 15 seconds by default",
    group: "Music",
    voice: true,
  },
  { name: "replay", description: "Start the track again", group: "Music", voice: true },
  {
    name: "volume",
    args: "<0-100>",
    description: "Set the room general volume (Admins & Moderators)",
    group: "Music",
    voice: true,
  },
  {
    name: "loop",
    args: "<off|track|queue>",
    description: "Repeat the track or the queue",
    group: "Music",
    voice: true,
  },
  { name: "queue", description: "Show what is coming up", group: "Music" },
  {
    name: "nowplaying",
    description: "Show the player with a seek bar",
    group: "Music",
  },
  { name: "history", description: "What this room played before", group: "Music" },
  { name: "longhistory", description: "Everything this room played lately (up to 250)", group: "Music" },
  { name: "shuffle", description: "Shuffle the queue", group: "Music", voice: true },
  { name: "clear", description: "Empty the queue", group: "Music", voice: true },
  {
    name: "remove",
    args: "<position>",
    description: "Remove one track from the queue",
    group: "Music",
    voice: true,
  },
  {
    name: "removedupes",
    description: "Drop duplicate tracks from the queue",
    group: "Music",
    voice: true,
  },
  {
    name: "move",
    args: "<from> <to>",
    description: "Reorder the queue",
    group: "Music",
    voice: true,
  },
  {
    name: "grab",
    description: "Send the current track to your DMs",
    group: "Music",
  },
  {
    name: "search",
    args: "<song name>",
    description: "Search without playing anything yet",
    group: "Music",
  },
  {
    name: "lyrics",
    args: "[song name]",
    description: "Lyrics for the current track",
    group: "Music",
  },
  {
    name: "lyricsnow",
    description: "The line playing right now",
    group: "Music",
  },
  { name: "autoplay", args: "<on|off>", description: "Keep playing smart related tracks", group: "Music" },
  { name: "radio", args: "<sad|party|dreamy|chill|…|off>", description: "Endless songs that fit a mood", group: "Music" },
  { name: "automix", args: "<on|off>", description: "Use smooth DJ-style transitions", group: "Music" },
  { name: "like", description: "Teach the bot you like this track", group: "Music" },
  { name: "dislike", description: "Keep this track out of autoplay", group: "Music" },
  { name: "stats", description: "Listening stats for this room", group: "Music" },
  { name: "wrapped", description: "This room's monthly music recap", group: "Music" },
  { name: "settings", description: "View the room's music settings", group: "Music" },

  // ---- the same bot, but on Discord ----
  {
    name: "join",
    description: "Bring the bot into your Discord voice channel",
    group: "Discord music",
  },
  { name: "karaoke", args: "<on|off>", description: "Duck the vocals (Discord)", group: "Discord music" },
  { name: "filter", args: "<preset>", description: "Audio filter preset (Discord)", group: "Discord music" },
  { name: "crossfade", args: "<seconds>", description: "Crossfade between tracks (Discord)", group: "Discord music" },
  { name: "sleeptimer", args: "<minutes>", description: "Stop playing after a while (Discord)", group: "Discord music" },
  { name: "247start", description: "Keep the bot in the channel (Discord)", group: "Discord music" },
  { name: "247stop", description: "Stop keeping the bot there (Discord)", group: "Discord music" },
  { name: "247status", description: "Is 24/7 mode on? (Discord)", group: "Discord music" },
  { name: "randomplay", description: "Play something from the library (Discord)", group: "Discord music" },
  { name: "artist", args: "<name>", description: "Play an artist (Discord)", group: "Discord music" },

  // ---- rooms and dashboards ----
  {
    name: "watch",
    args: "[link or search] [original|8|4]",
    description: "Watch Together in your voice room; with a link, add it to the party (or play it on the room's screen)",
    group: "Rooms",
  },
  {
    name: "reels",
    args: "[topics]",
    description: "Reels Together in your voice room: swipe Shorts as a group, the feed learns what you like",
    group: "Rooms",
  },
  { name: "web", description: "Open the music dashboard", group: "Rooms" },
  {
    name: "player",
    args: "[lyrics|queue|search|playlists|dj]",
    description: "Full-screen music player: synced lyrics, up next, search, playlists and a DJ",
    group: "Rooms",
  },
  {
    name: "dj",
    description: "Open the DJ booth: two decks, mixer, FX and Auto DJ",
    group: "Rooms",
  },

  // ---- D&D ----
  {
    name: "roll",
    args: "<d20+5 | stealth | init> [adv|dis|crit]",
    description: "Roll dice or sheet checks: /roll d20+5, /roll stealth adv, /roll dex save, /roll init",
    group: "D&D",
  },
  {
    name: "gmroll",
    args: "<d20+5 | perception> [adv|dis|crit]",
    description: "Roll in secret: only you see the result (/gmroll perception, /gmroll d20+4)",
    group: "D&D",
  },
  {
    name: "blindroll",
    args: "<d20+5 | perception> [adv|dis|crit]",
    description: "Roll blindly: only the GM sees the result (/blindroll stealth, /blindroll d20+4)",
    group: "D&D",
  },
  {
    name: "ic",
    args: "[message]",
    description: "Speak in character with your sheet name and portrait (or toggle IC mode)",
    group: "D&D",
  },
  {
    name: "v",
    args: "<pool> [h<hunger>] [d<difficulty>] [label]",
    description: "Vampire V5 roll: d10 pool with red Hunger dice (/v 7 h2 d3 Strength + Brawl)",
    group: "D&D",
  },
  {
    name: "gmv",
    args: "<pool> [h<hunger>] [d<difficulty>] [label]",
    description: "Vampire V5 roll in secret: only you see the result",
    group: "D&D",
  },
  {
    name: "rouse",
    args: "[2] [h<hunger>] [label]",
    description: "Rouse check: 6+ keeps your Hunger, anything less adds one (/rouse h2 Celerity)",
    group: "D&D",
  },
  {
    name: "w",
    args: "<name> <message>",
    description: "Whisper: only they see it, and it is never saved (/w sam meet me at the door · /w sam,kit you hear a click)",
    group: "Hoffle",
  },
  { name: "coinflip", description: "Flip a coin", group: "D&D" },
  { name: "spell", args: "<fireball | cast|list|add>", description: "Look up a spell or run bot spellbook (/spell cast)", group: "D&D" },
  { name: "monster", args: "<goblin> [2024]", description: "Look up a monster's stat block", group: "D&D" },
  { name: "item", args: "<longsword>", description: "Look up an item", group: "D&D" },
  { name: "feat", args: "<alert>", description: "Look up a feat", group: "D&D" },
  { name: "race", args: "<half-orc>", description: "Look up a race", group: "D&D" },
  { name: "class", args: "<paladin>", description: "Look up a class", group: "D&D" },
  { name: "subclass", args: "<oath of vengeance>", description: "Look up a subclass", group: "D&D" },
  { name: "initiative", description: "Manage shared combat initiative (companion / bot)", group: "D&D" },
  { name: "bard", description: "Control Tavern Bard music in voice (companion / bot)", group: "D&D" },
  { name: "hp", description: "Adjust character hit points (companion / bot)", group: "D&D" },
  { name: "character", description: "Your character sheet (companion app)", group: "D&D" },
  { name: "inventory", description: "Your inventory (companion app)", group: "D&D" },
  { name: "condition", description: "Track conditions (companion app)", group: "D&D" },
  { name: "levelup", description: "Level up (companion app)", group: "D&D" },
  { name: "rest", description: "Short or long rest (companion app)", group: "D&D" },
  { name: "deathsave", description: "Roll a death save (companion app)", group: "D&D" },
  { name: "gmview", description: "Open the GM panel (companion app)", group: "D&D" },
  { name: "dnd", description: "Open the D&D companion", group: "D&D" },
  {
    name: "record",
    args: "<setup|start|pause|resume|marker|scene|stop|status>",
    description: "Control a consent-gated D&D session recording",
    group: "D&D",
    voice: true,
  },

  // ---- Huddle itself ----
  {
    name: "poll",
    description: "Start a poll: /poll Question? | option | option",
    group: "Hoffle",
    args: "Question? | option | option",
  },
  {
    name: "ask",
    args: "<question>",
    description: "Ask the AI; it searches the web when the question needs it",
    group: "Hoffle",
  },
  {
    name: "summarize",
    description: "Catch up: a private AI summary of this channel's recent messages",
    group: "Hoffle",
  },
  {
    name: "remind",
    args: "<10m | 2h | 1d | 18:30> <what>",
    description: "Remind yourself later; it arrives in your Notes even if you are offline",
    group: "Hoffle",
  },
  {
    name: "recap",
    args: "[weekly|start|stop]",
    description: "This server's week in numbers; /recap start keeps notes of your call and posts a recap here when it ends",
    group: "Hoffle",
  },
  {
    name: "schedule",
    args: "<10m | 2h | 18:30 | tomorrow 9:00> <message>",
    description: "Post a message here later, as you (/schedule alone lists and cancels them)",
    group: "Hoffle",
  },
  {
    name: "game",
    args: "<tictactoe | connect4 | rps | mines | rota>",
    description: "Invite the conversation to a game",
    group: "Hoffle",
  },
  {
    name: "tts",
    args: "<message>",
    description: "Send a message read aloud to everyone in the channel (/tts off to mute)",
    group: "Hoffle",
  },
  {
    name: "say",
    args: "<text>",
    description: "Speak text (up to 200 characters) aloud in your voice channel",
    group: "Hoffle",
    voice: true,
  },
  {
    name: "ttsvoice",
    args: "[tempo 0.6-1.3] [pitch 0.75-1.15] [robot] | reset",
    description: "How your /tts and /say sound: slower tempo, deeper pitch, a robot voice (e.g. /ttsvoice tempo 0.85 robot)",
    group: "Hoffle",
  },
  {
    name: "ttsstop",
    description: "Admins: stop every /tts and /say playing right now, for everyone",
    group: "Hoffle",
  },
  { name: "flip", description: "Flip a coin", group: "Hoffle" },
  { name: "8ball", args: "[question]", description: "Ask the magic 8-ball", group: "Hoffle" },
  { name: "choose", args: "<a, b, c>", description: "Pick one for you: /choose pizza, tacos, sushi", group: "Hoffle" },
  { name: "rps", args: "<rock|paper|scissors>", description: "Rock, paper, scissors against the bot", group: "Hoffle" },
  { name: "shrug", description: "¯\\_(ツ)_/¯", group: "Hoffle" },
  { name: "rank", args: "[@user]", description: "Show your (or another member's) server level & XP rank card", group: "Hoffle" },
  { name: "levels", description: "Show this server's top XP leaderboard & public leaderboard link", group: "Hoffle" },
  { name: "warn", args: "<@user> <reason>", description: "Moderators: warn a member (auto-escalates if configured)", group: "Hoffle" },
  { name: "infractions", args: "[@user]", description: "View warnings for yourself or a member", group: "Hoffle" },
  { name: "clear-warns", args: "<@user>", description: "Moderators: clear all warnings for a member", group: "Hoffle" },
  { name: "clear", args: "<1-100>", description: "Moderators: bulk-delete recent messages in this channel", group: "Hoffle" },
  { name: "balance", args: "[@user]", description: "Check your (or another member's) server currency balance", group: "Hoffle" },
  { name: "daily", description: "Claim your daily server currency reward", group: "Hoffle" },
  { name: "work", description: "Work to earn server currency", group: "Hoffle" },
  { name: "pay", args: "<@user> <amount>", description: "Send server currency to another member", group: "Hoffle" },
  { name: "shop", description: "Browse the server's role & item shop", group: "Hoffle" },
  { name: "buy", args: "<item name>", description: "Buy an item or role from the server shop", group: "Hoffle" },
  { name: "richest", description: "View the server's wealthiest members", group: "Hoffle" },
  { name: "birthday", args: "<MM-DD | off>", description: "Set or clear your birthday for server announcements", group: "Hoffle" },
  { name: "birthdays", description: "List upcoming member birthdays in this server", group: "Hoffle" },
  {
    name: "markdown",
    description: "Toggle markdown tips and code snippet helpers (e.g. ```cpp)",
    group: "Hoffle",
  },
  {
    name: "purge",
    args: "<count 1-100> [@username]",
    description: "Moderators: bulk-delete recent messages in this channel",
    group: "Hoffle",
  },
    { name: "help", description: "How commands work here", group: "Hoffle" },
];

export const MUSIC_COMMANDS = new Set(
  SLASH_COMMANDS.filter((command) => command.group === "Music").map(
    (command) => command.name,
  ),
);

/** Commands that can change what everyone hears require actually joining voice. */
export const VOICE_REQUIRED_MUSIC_COMMANDS = new Set(
  SLASH_COMMANDS.filter(
    (command) => command.group === "Music" && command.voice,
  ).map((command) => command.name),
);

/** Handled by the bot's Discord side and reported back into the channel. */
export const DISCORD_ONLY_COMMANDS = new Set(
  SLASH_COMMANDS.filter((command) => command.group === "Discord music").map(
    (command) => command.name,
  ),
);

/** Answered from the D&D compendium. */
export const LOOKUP_COMMANDS = new Set([
  "spell",
  "monster",
  "item",
  "feat",
  "race",
  "class",
  "subclass",
]);

/** Character-sheet features that need the companion app's own login. */
export const DND_LINK_COMMANDS = new Set([
  "character",
  "inventory",
  "condition",
  "create",
  "edit",
  "levelup",
  "rest",
  "deathsave",
  "gmview",
  "importpdf",
  "switch",
  "ask_gm",
  "dnd",
  "campaign",
  "initiative",
  "bard",
  "hp",
]);

/** Extra spellings that behave like a listed command. */
export const COMMAND_ALIASES: Record<string, string> = {
  np: "nowplaying",
  previous: "history",
  campaign: "dnd",
  whisper: "w",
  webui: "web",
  music: "web",
  join: "join",
  "247": "247status",
};

/**
 * @param extra commands registered by connected bots, which are discovered at
 *   runtime rather than shipped in this list.
 */
const SECONDARY_COMPANION_STUBS = new Set([
  "inventory",
  "condition",
  "levelup",
  "rest",
  "deathsave",
  "gmview",
  "coinflip",
]);

export function matchCommands(
  query: string,
  extra: SlashCommand[] = [],
  disabledModules: string[] = [],
): SlashCommand[] {
  // A bot may register a name Hoffle already uses; the built-in wins, so a
  // third-party bot cannot shadow /play or /record. The exception is the D&D
  // stubs that only link out to the companion: a connected D&D bot does
  // those for real, so its version replaces the stub.
  const disabled = new Set(disabledModules);
  const builtinNames = new Set(SLASH_COMMANDS.map((command) => command.name));
  const extraNames = new Set(extra.map((command) => command.name));
  const replaced = (name: string) => DND_LINK_COMMANDS.has(name) && extraNames.has(name);
  const all = [
    ...SLASH_COMMANDS.filter((command) => !replaced(command.name)),
    ...extra.filter((command) => !builtinNames.has(command.name) || replaced(command.name)),
  ].filter((command) => {
    if (disabled.has("dnd") && command.group === "D&D") return false;
    if ((disabled.has("music") || disabled.has("music-bot")) && (command.group === "Music" || command.group === "Discord music" || command.name === "web" || command.name === "dj")) return false;
    if (disabled.has("discord-music") && command.group === "Discord music") return false;
    if (disabled.has("games") && command.name === "game") return false;
    return true;
  });
  const term = query.replace(/^\//, "").toLowerCase().trim();
  if (!term) {
    // Keep the initial `/` list focused by hiding unreplaced companion link stubs & Discord-only bridge commands until typed.
    return all.filter(
      (command) =>
        command.group !== "Discord music" &&
        !(SECONDARY_COMPANION_STUBS.has(command.name) && !extraNames.has(command.name)),
    );
  }
  // Exact name first, then name prefixes, then description matches, so Enter
  // on a fully typed "/character" runs /character, not the first command
  // whose description happens to mention characters.
  const rank = (command: SlashCommand) =>
    command.name === term ? 0 : command.name.startsWith(term) ? 1 : 2;
  return all
    .filter(
      (command) =>
        command.name.startsWith(term) ||
        command.description.toLowerCase().includes(term),
    )
    .sort((a, b) => rank(a) - rank(b));
}

export function findCommand(query: string): SlashCommand | undefined {
  const clean = query.trim().split(/\s+/)[0].replace(/^\//, "").toLowerCase();
  if (!clean) return undefined;
  return SLASH_COMMANDS.find((cmd) => cmd.name.toLowerCase() === clean);
}
