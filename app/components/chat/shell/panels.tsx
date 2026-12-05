"use client";

import type { VoiceApi } from "../../../hooks/use-voice";
import { GameServerWidget } from "../../game-server-widget";
import { type DragEvent, type MouseEvent, type ReactNode, useEffect, useState } from "react";
import type { PlayerState } from "@/lib/protocol";
import { MessageAttachmentFiles } from "../../message-file-card";
import { MsnAdBanner, MsnWhatsNew } from "../../msn-chrome";
import type { PublicChannel, PublicServer } from "@/lib/servers";
import { PRESENCE, memberActivityLine, type Member, type PresenceStatus, type PublicUser } from "@/lib/users";
import { activeUntil } from "@/lib/timeouts";
import { RolePickerDialog } from "../../role-picker";
import { pickableRoles } from "@/lib/role-picker";
import { Search, Bell, BellOff, CheckCheck, Pin, Tags, Settings, Users, Pencil, Plus, Trash2, LogOut, StickyNote, MessageSquare, PhoneCall, ChevronDown, X, UserPlus, Send, Timer, CalendarDays, Compass, MessageCircle, Mic, Globe, Sparkles } from "lucide-react";
import { Avatar } from "../../avatar";
import { AvatarDecoration, NameplateArt, nameplateClass } from "../../cosmetics-lite";
import { StyledName } from "../../profile-style-parts";
import { MessageBody, StyledText, type MentionChannel } from "../../message-body";
import { eventIsOpen, eventWhen } from "../../events-panel";
import { ServerInviteCard, type ResolvedInvite } from "../../server-invite-card";
import { railEntries, type ServerFolder } from "@/lib/server-folders";
import { MiniMusicBar } from "../../mini-music-bar";
import { openMusicPlayer } from "../../music-player-store";
import { type Message, type DmSummary } from "../../../lib/chat/types";
import { DM_HOME } from "../../../lib/chat/constants";
import { formatClientTime, formatClientDateTime } from "../../../lib/chat/format";
import { extractInviteCodes } from "../../../lib/chat/invites";
import { Icon } from "../icon-button";
import { MiniVoiceBar } from "../mini-voice-bar";
import { WidgetArea } from "../../widgets/widget-area";
import { useLayoutPrefs } from "@/app/lib/layout-store";
import { RailQuickDms } from "../rail";
import { RemoteServersRail } from "../remote-servers-rail";
import { StatusMenu } from "../status-menu";
import { AddAccountModal } from "../../account-switcher";
import { UserFooter } from "../../user-footer";
import { type UserMenuTarget, type VoicePref } from "../../user-menu";
import { screenQualityLabel } from "../../../hooks/use-voice";
import { ScreenShareSetup } from "../../screen-share-setup";
import { apiFetch } from "../../../lib/client";
import { useI18n } from "../../../lib/i18n-context";
import { useUiMode } from "../../../lib/ui-mode";
import { channelKindInfo } from "@/lib/channel-kinds";
import { PrideBadges } from "../../pride-badges";
import { ForwardedMessageCard } from "../../forwarded-message-card";
import { ThemeShareCard } from "../../theme-share-card";
import { ImageGallery } from "../../image-gallery";
import { type Theme, importThemeCode } from "@/lib/themes";
import { fitComposer } from "../../../lib/chat/shell-helpers";
import type { Dispatch, SetStateAction, RefObject } from "react";
import type { VoiceParticipant, ClientEvent, RecordingState } from "@/lib/protocol";
import type { PublicEvent } from "@/lib/events";
import type { PublicCategory } from "@/lib/servers";
import { RoleIcon } from "../../role-icon";
import type { MsnContacts } from "@/lib/msn-contacts";
import type { WhatsNewEntry } from "../../../hooks/use-msn-extras";

export function ServerRail({
  inDmHome,
  setActiveServerId,
  setActiveChannelId,
  visibleDms,
  setStageChannelId,
  setMobileNav,
  dmUnreadTotal,
  servers,
  serverFolders,
  renderRailServer,
  renderRailFolder,
  createServer,
  openDirectory,
  activeChannelId,
  unread,
  voiceRooms,
  presenceOf,
  statusOpen,
  myStatus,
  myCustomStatus,
  savePresence,
  autoIdleRef,
  setStatusOpen,
  msnTheme,
  shareListening,
  setShareListening,
  autoReply,
  setAutoReply,
  showCustomPrompt,
  setSoundsOpen,
  setPictureOpen,
  setTodayOpen,
  setSettingsOpen,
}: {
  inDmHome: boolean;
  setActiveServerId: Dispatch<SetStateAction<string | null>>;
  setActiveChannelId: Dispatch<SetStateAction<string | null>>;
  visibleDms: DmSummary[];
  setStageChannelId: Dispatch<SetStateAction<string | null>>;
  setMobileNav: Dispatch<SetStateAction<boolean>>;
  dmUnreadTotal: number;
  servers: PublicServer[];
  serverFolders: ServerFolder[];
  renderRailServer: (server: PublicServer) => React.JSX.Element;
  renderRailFolder: (folder: ServerFolder, folderServers: PublicServer[]) => React.JSX.Element;
  createServer: () => void;
  openDirectory?: () => void;
  activeChannelId: string | null;
  unread: Record<string, { unread: boolean; count: number; mentions: number; }>;
  voiceRooms: Record<string, VoiceParticipant[]>;
  presenceOf: (member: Member) => PresenceStatus | "offline";
  statusOpen: boolean;
  myStatus: PresenceStatus;
  myCustomStatus: string | null;
  savePresence: (patch: { status?: PresenceStatus; customStatus?: string | null; clearAfterMs?: number | null }) => Promise<void>;
  autoIdleRef: RefObject<boolean>;
  setStatusOpen: Dispatch<SetStateAction<boolean>>;
  msnTheme: boolean;
  shareListening: boolean;
  setShareListening: Dispatch<SetStateAction<boolean>>;
  autoReply: string | null;
  setAutoReply: Dispatch<SetStateAction<string | null>>;
  showCustomPrompt: (options: { title: string; message?: string; defaultValue?: string; placeholder?: string; confirmText?: string; maxLength?: number; onConfirm: (val?: string) => void; }) => void;
  setSoundsOpen: Dispatch<SetStateAction<boolean>>;
  setPictureOpen: Dispatch<SetStateAction<boolean>>;
  setTodayOpen: Dispatch<SetStateAction<boolean>>;
  setSettingsOpen: Dispatch<SetStateAction<boolean>>;
}) {
  const { t } = useI18n();
  const [addAccountOpen, setAddAccountOpen] = useState(false);
  return (
    <>
      <aside className="rail" aria-label={t("rail.servers")}>
      <div className="rail-item">
        {inDmHome && <span className="rail-active-pill" />}
        <button
          className={`brand-mark ${inDmHome ? "active-space" : ""}`}
          aria-label={t("rail.dms")}
          title={t("rail.dms")}
          onClick={() => {
            setActiveServerId(DM_HOME);
            // Home opens on Friends, where Active now shows what everyone is up to.
            setActiveChannelId(null);
            setStageChannelId(null);
            setMobileNav(false);
          }}
        >
          h
          {dmUnreadTotal > 0 && !inDmHome && (
            <span className="rail-badge">{dmUnreadTotal}</span>
          )}
        </button>
      </div>

      <div className="rail-divider" />
      {railEntries(servers, serverFolders).map((entry) =>
        entry.kind === "server"
          ? renderRailServer(entry.server)
          : renderRailFolder(entry.folder, entry.servers),
      )}
      <RemoteServersRail />
      <button
        className="space-mark add-space"
        aria-label={t("rail.createServer")}
        title={t("rail.createServer")}
        onClick={createServer}
      >
        +
      </button>
      {openDirectory && (
        <button
          className="space-mark add-space"
          aria-label={t("rail.explore")}
          title={t("rail.explore")}
          onClick={openDirectory}
        >
          <Compass size={16} />
        </button>
      )}

      <div className="rail-divider" />

      {/* Quick DMs directly on rail from Figma design */}
      <RailQuickDms
        dms={visibleDms}
        inDmHome={inDmHome}
        activeChannelId={activeChannelId}
        unread={unread}
        voiceRooms={voiceRooms}
        presenceOf={presenceOf}
        onOpen={(channelId) => {
          setActiveServerId(DM_HOME);
          setActiveChannelId(channelId);
          setStageChannelId(null);
          setMobileNav(false);
        }}
      />
      <div className="rail-spacer" />

      {statusOpen && (
        <StatusMenu
          myStatus={myStatus}
          myCustomStatus={myCustomStatus}
          savePresence={savePresence}
          autoIdleRef={autoIdleRef}
          setStatusOpen={setStatusOpen}
          msnTheme={msnTheme}
          shareListening={shareListening}
          setShareListening={setShareListening}
          autoReply={autoReply}
          setAutoReply={setAutoReply}
          showCustomPrompt={showCustomPrompt}
          setSoundsOpen={setSoundsOpen}
          setPictureOpen={setPictureOpen}
          setTodayOpen={setTodayOpen}
          setSettingsOpen={setSettingsOpen}
          onAddAccount={() => setAddAccountOpen(true)}
        />
      )}
      {/* 
      <Avatar
        className="profile-dot"
        avatar={user.avatar}
        avatarUrl={user.avatarUrl}
        color={user.color}
        title={
          myCustomStatus ||
          `${PRESENCE[myStatus].label} · click for status, right-click for settings`
        }
        onClick={() => setStatusOpen((open) => !open)}
        onContextMenu={(event) => {
          event.preventDefault();
          setSettingsOpen(true);
        }}
      >
        <span
          className="presence-dot"
          style={{
            background: hub.connected
              ? PRESENCE[myStatus].color
              : PRESENCE.invisible.color,
          }}
        />
      </Avatar> */}
    </aside>
    <AddAccountModal open={addAccountOpen} onClose={() => setAddAccountOpen(false)} />
    </>
  );
}

export function ChannelSidebar({
  mobileNav,
  setMobileNav,
  activeServer,
  inDmHome,
  setServerMenuOpen,
  serverMenuOpen,
  canOpenServerSettings,
  setServerSettingsOpen,
  canCreateServerInvites,
  openInviteDialog,
  showCustomPrompt,
  canManageServer,
  setServers,
  canManageChannels,
  setKindMenu,
  markServerRead,
  setNotifyLevel,
  channelPrefs,
  showCustomConfirm,
  leaveServer,
  setActiveServerId,
  setGlobalSearchOpen,
  setActiveChannelId,
  setStageChannelId,
  activeChannelId,
  stageChannelId,
  pendingFriendCount,
  user,
  setGroupDialog,
  openDm,
  visibleDms,
  unread,
  setUserMenu,
  setGroupDmMenu,
  openUserMenu,
  hub,
  voiceRooms,
  togglePinDm,
  setDmClosed,
  addCategory,
  kindMenu,
  renderKindMenu,
  nextEvent,
  setEventsOpen,
  serverEvents,
  categoryDropProps,
  channelLayout,
  renderChannel,
  renderTalkRoom,
  collapsedCats,
  toggleCategory,
  renameCategory,
  deleteCategory,
  roomPlayer,
  player,
  voice,
  servers,
  dmCall,
  quickSoundboardOpen,
  setQuickSoundboardOpen,
  sidebarShareSetupOpen,
  setSidebarShareSetupOpen,
  voiceSoundboardAllowed,
  myStatus,
  myCustomStatus,
  setStatusOpen,
  setSettingsOpen,
  onSidebarResizeDown,
}: {
  mobileNav: boolean;
  setMobileNav: Dispatch<SetStateAction<boolean>>;
  activeServer: PublicServer | null;
  inDmHome: boolean;
  setServerMenuOpen: Dispatch<SetStateAction<boolean>>;
  serverMenuOpen: boolean;
  canOpenServerSettings: boolean;
  setServerSettingsOpen: Dispatch<SetStateAction<boolean>>;
  canCreateServerInvites: boolean;
  openInviteDialog: () => void;
  showCustomPrompt: (options: { title: string; message?: string; defaultValue?: string; placeholder?: string; confirmText?: string; maxLength?: number; onConfirm: (val?: string) => void; }) => void;
  canManageServer: boolean;
  setServers: Dispatch<SetStateAction<PublicServer[]>>;
  canManageChannels: boolean;
  setKindMenu: Dispatch<SetStateAction<{ categoryId: string | null; } | null>>;
  markServerRead: (server: PublicServer) => void;
  setNotifyLevel: (key: string, level: string, durationMs?: number) => void;
  channelPrefs: Record<string, string>;
  showCustomConfirm: (options: { title: string; message?: string; isDanger?: boolean; confirmText?: string; cancelText?: string; onConfirm: () => void; onCancel?: () => void; }) => void;
  leaveServer: (serverId: string) => void;
  setActiveServerId: Dispatch<SetStateAction<string | null>>;
  setGlobalSearchOpen: Dispatch<SetStateAction<boolean>>;
  setActiveChannelId: Dispatch<SetStateAction<string | null>>;
  setStageChannelId: Dispatch<SetStateAction<string | null>>;
  activeChannelId: string | null;
  stageChannelId: string | null;
  pendingFriendCount: number;
  user: PublicUser;
  setGroupDialog: Dispatch<SetStateAction<{ mode: "create"; } | { mode: "add"; channelId: string; } | null>>;
  openDm: (targetId: string) => Promise<void>;
  visibleDms: DmSummary[];
  unread: Record<string, { unread: boolean; count: number; mentions: number; }>;
  setUserMenu: Dispatch<SetStateAction<UserMenuTarget | null>>;
  setGroupDmMenu: Dispatch<SetStateAction<{ dm: DmSummary; x: number; y: number; } | null>>;
  openUserMenu: (event: MouseEvent, member: Member, opts?: { dmChannelId?: string; dmPinned?: boolean; }) => void;
  hub: { send: (event: ClientEvent) => boolean; serverNow: () => number; connected: boolean; connectionId: string | null; session: number; online: Set<string>; voice: Record<string, VoiceParticipant[]>; players: Record<string, PlayerState>; recordings: Record<string, RecordingState>; forcedMutes: Set<string>; };
  voiceRooms: Record<string, VoiceParticipant[]>;
  togglePinDm: (channelId: string, pinned: boolean) => Promise<void>;
  setDmClosed: (channelId: string, closed: boolean) => Promise<void>;
  addCategory: () => Promise<void>;
  kindMenu: { categoryId: string | null; } | null;
  renderKindMenu: (categoryId: string | null) => React.JSX.Element;
  nextEvent: PublicEvent | null;
  setEventsOpen: Dispatch<SetStateAction<boolean>>;
  serverEvents: PublicEvent[];
  categoryDropProps: (categoryId: string | null) => { onDragOver?: undefined; onDrop?: undefined; } | { onDragOver: (event: DragEvent<HTMLElement>) => void; onDrop: (event: DragEvent<HTMLElement>) => void; };
  channelLayout: { uncategorised: PublicChannel[]; grouped: { category: PublicCategory; channels: PublicChannel[]; }[]; };
  renderChannel: (channel: PublicChannel) => React.JSX.Element;
  renderTalkRoom: (channel: PublicChannel) => React.JSX.Element;
  collapsedCats: Set<string>;
  toggleCategory: (id: string) => void;
  renameCategory: (categoryId: string, current: string) => Promise<void>;
  deleteCategory: (categoryId: string, name: string) => Promise<void>;
  roomPlayer: PlayerState | null;
  player: { position: number; blocked: boolean; unblock: () => void; prime: () => void; };
  voice: VoiceApi;
  servers: PublicServer[];
  dmCall: { channelId: string; otherUser: { id: string; displayName: string; avatar?: string; avatarUrl?: string | null; color?: string; }; status: "calling" | "connected"; startTime: number; isVideo?: boolean; seenOther?: boolean; } | null;
  quickSoundboardOpen: boolean;
  setQuickSoundboardOpen: Dispatch<SetStateAction<boolean>>;
  sidebarShareSetupOpen: boolean;
  setSidebarShareSetupOpen: Dispatch<SetStateAction<boolean>>;
  voiceSoundboardAllowed: boolean;
  myStatus: PresenceStatus;
  myCustomStatus: string | null;
  setStatusOpen: Dispatch<SetStateAction<boolean>>;
  setSettingsOpen: Dispatch<SetStateAction<boolean>>;
  onSidebarResizeDown: (e: React.MouseEvent) => void;
}) {
  const { t } = useI18n();
  const simpleUi = useUiMode() === "simple";
  const musicWidgetPlaced = useLayoutPrefs().widgets.some((widget) => widget.id === "music");
  const [rolePickerOpen, setRolePickerOpen] = useState(false);
  return (
    <aside className={`sidebar ${mobileNav ? "mobile-open" : ""}`}>
      {rolePickerOpen && activeServer && !inDmHome && (
        <RolePickerDialog server={activeServer} onClose={() => setRolePickerOpen(false)} />
      )}
      {/* Mobile close button from Figma */}
      <div className="mobile-drawer-header md:hidden">
        <button
          type="button"
          className="mobile-drawer-close"
          onClick={() => setMobileNav(false)}
          aria-label={t("sidebar.closeMenu")}
        >
          <X size={18} />
        </button>
      </div>
      <header className={`space-header ${inDmHome ? "dm-space-header" : ""}`} style={{ position: "relative" }}>
        {inDmHome ? (
          <button
            type="button"
            onClick={() => setGlobalSearchOpen(true)}
            className="dm-find-conversation-btn"
            title={t("sidebar.searchUsers")}
          >
            <span className="truncate">{t("sidebar.findConversation")}</span>
          </button>
        ) : activeServer ? (
          <>
            <button
              type="button"
              className="space-name-button discord-space-trigger"
              onPointerDown={(e) => {
                if (serverMenuOpen) e.stopPropagation();
              }}
              onClick={() => setServerMenuOpen((o) => !o)}
              title={t("sidebar.serverMenu")}
              aria-label={t("sidebar.serverMenu")}
              aria-expanded={serverMenuOpen}
            >
              <span className="eyebrow">
                {t(activeServer.isPublic ? "sidebar.publicSpace" : "sidebar.privateSpace")}
              </span>
              <span className="space-title-row">
                {activeServer.isPublic ? (
                  <Globe size={15} className="space-kind-badge" aria-hidden="true" />
                ) : (
                  <Sparkles size={15} className="space-kind-badge" aria-hidden="true" />
                )}
                <h1>{activeServer.name}</h1>
                <ChevronDown size={16} className="space-chevron" aria-hidden="true" />
              </span>
            </button>
            {canCreateServerInvites && (
              <Icon label={t("sidebar.menu.createInvite")} onClick={openInviteDialog}>
                <UserPlus size={17} />
              </Icon>
            )}
          </>
        ) : (
          <div>
            <h1>Hoffle</h1>
          </div>
        )}

        {serverMenuOpen && !inDmHome && activeServer && (
          <div className="server-menu-dropdown" role="menu">
            {canOpenServerSettings && (
              <button
                type="button"
                onClick={() => {
                  setServerMenuOpen(false);
                  setServerSettingsOpen(true);
                }}
              >
                <span className="flex items-center gap-2">
                  <Settings size={16} /> {t("sidebar.menu.serverSettings")}
                </span>
              </button>
            )}
            {canCreateServerInvites && (
              <button
                type="button"
                onClick={() => {
                  setServerMenuOpen(false);
                  openInviteDialog();
                }}
              >
                <span className="flex items-center gap-2">
                  <UserPlus size={16} /> {t("sidebar.menu.createInvite")}
                </span>
              </button>
            )}
            {canManageServer && (
              <button
                type="button"
                onClick={() => {
                  setServerMenuOpen(false);
                  showCustomPrompt({
                    title: t("sidebar.menu.rename"),
                    message: t("sidebar.menu.renamePrompt"),
                    defaultValue: activeServer.name,
                    confirmText: t("sidebar.menu.saveName"),
                    onConfirm: async (name) => {
                      if (!name?.trim()) return;
                      const data = await apiFetch<{ servers: PublicServer[] }>(
                        `/api/servers/${activeServer.id}`,
                        { method: "PATCH", body: JSON.stringify({ name: name.trim() }) },
                      ).catch(() => null);
                      if (data) setServers(data.servers);
                    },
                  });
                }}
              >
                <span className="flex items-center gap-2">
                  <Pencil size={16} /> {t("sidebar.menu.rename")}
                </span>
              </button>
            )}
            {canManageChannels && (
              <button
                type="button"
                onClick={() => {
                  setServerMenuOpen(false);
                  // The same five-kind picker as the sidebar's "+".
                  setKindMenu({ categoryId: null });
                }}
              >
                <span className="flex items-center gap-2">
                  <Plus size={16} /> {t("sidebar.menu.createChannel")}
                </span>
              </button>
            )}
            <button
              type="button"
              onClick={() => {
                setServerMenuOpen(false);
                markServerRead(activeServer);
              }}
            >
              <span className="flex items-center gap-2">
                <CheckCheck size={16} /> {t("sidebar.menu.markRead")}
              </span>
            </button>
            {pickableRoles(activeServer.roles).length > 0 && (
              <button
                type="button"
                onClick={() => {
                  setServerMenuOpen(false);
                  setRolePickerOpen(true);
                }}
              >
                <span className="flex items-center gap-2">
                  <Tags size={16} /> {t("sidebar.menu.pickRoles")}
                </span>
              </button>
            )}
            <div className="server-menu-divider" />
            <div className="px-3 py-1 text-[10px] font-semibold uppercase tracking-wider text-white/40">
              {t("sidebar.menu.notifications")}
            </div>
            {(
              [
                ["all", t("notify.all")],
                ["mentions", t("notify.mentions")],
                ["nothing", t("notify.nothing")],
              ] as const
            ).map(([lvl, lbl]) => {
              const key = `server:${activeServer.id}`;
              const current = channelPrefs[key] || "all";
              return (
                <button
                  key={lvl}
                  type="button"
                  onClick={() => {
                    setNotifyLevel(key, lvl);
                    setServerMenuOpen(false);
                  }}
                >
                  <span className="flex items-center gap-2">
                    <Bell size={14} />
                    {current === lvl ? `● ${lbl}` : `○ ${lbl}`}
                  </span>
                </button>
              );
            })}
            <div className="server-menu-divider" />
            {activeServer.ownerId !== user.id && (
              <button
                type="button"
                className="danger"
                onClick={() => {
                  setServerMenuOpen(false);
                  showCustomConfirm({
                    title: t("sidebar.menu.leaveTitle", { name: activeServer.name }),
                    message: t("sidebar.menu.leaveMessage"),
                    isDanger: true,
                    confirmText: t("sidebar.menu.leave"),
                    onConfirm: () => leaveServer(activeServer.id),
                  });
                }}
              >
                <span className="flex items-center gap-2">
                  <LogOut size={16} /> {t("sidebar.menu.leave")}
                </span>
              </button>
            )}
            {canManageServer && (
              <button
                type="button"
                className="danger"
                onClick={() => {
                  setServerMenuOpen(false);
                  showCustomConfirm({
                    title: t("sidebar.menu.deleteTitle", { name: activeServer.name }),
                    message: t("sidebar.menu.deleteMessage"),
                    isDanger: true,
                    confirmText: t("sidebar.menu.delete"),
                    onConfirm: async () => {
                      const data = await apiFetch<{ servers: PublicServer[] }>(
                        `/api/servers/${activeServer.id}`,
                        { method: "DELETE" },
                      ).catch(() => null);
                      if (data) {
                        setServers(data.servers);
                        setActiveServerId(data.servers[0]?.id || null);
                      }
                    },
                  });
                }}
              >
                <span className="flex items-center gap-2">
                  <Trash2 size={16} /> {t("sidebar.menu.delete")}
                </span>
              </button>
            )}
          </div>
        )}
      </header>

      <WidgetArea area="sidebar-top" />

      {inDmHome ? (
        <nav className="channel-nav" aria-label={t("sidebar.conversations")}>
          <div className="px-2 pt-1 pb-2">
            <button
              type="button"
              onClick={() => {
                setActiveChannelId(null);
                setStageChannelId(null);
                setMobileNav(false);
              }}
              className={`w-full flex items-center gap-3 px-3 py-2 rounded-lg text-sm font-bold transition-colors ${!activeChannelId && !stageChannelId
                ? "bg-white/[0.12] text-white"
                : "text-[var(--muted)] hover:bg-white/[0.05] hover:text-white"
                }`}
            >
              <Users size={18} className={!activeChannelId && !stageChannelId ? "text-[var(--lavender)]" : "text-[#7c7599]"} />
              <span className="flex-1 text-left">{t("sidebar.friends")}</span>
              {pendingFriendCount > 0 && (
                <span className="text-xs px-2 py-0.5 rounded-full bg-rose-500 text-white font-black text-[11px] leading-tight">
                  {pendingFriendCount}
                </span>
              )}
            </button>
          </div>

          <div className="section-label flex items-center justify-between">
            <span>{t("sidebar.directMessages")}</span>
            {user && (
              <span className="flex items-center gap-2">
              <button
                type="button"
                className="hover:text-white transition-colors"
                title={t("sidebar.createDm")}
                aria-label={t("sidebar.createDm")}
                onClick={() => setGroupDialog({ mode: "create" })}
              >
                <Plus size={14} />
              </button>
              <button
                type="button"
                className="hover:text-white transition-colors"
                title={t("sidebar.noteToSelf")}
                onClick={() => void openDm(user.id)}
              >
                <StickyNote size={14} />
              </button>
              </span>
            )}
          </div>
          {visibleDms.map((dm) => {
            const isSelf = Boolean(user && dm.user.id === user.id);
            return (
              <div key={dm.channelId} className={`dm-row ${dm.pinned ? "is-pinned" : ""}`}>
              <button
                className={`channel dm-channel ${activeChannelId === dm.channelId ? "selected" : ""} ${unread[dm.channelId]?.unread ? "has-unread" : ""
                  }`}
                onClick={() => {
                  setActiveChannelId(dm.channelId);
                  setStageChannelId(null);
                  setMobileNav(false);
                }}
                onContextMenu={(event) => {
                  event.preventDefault();
                  if (dm.group) {
                    setUserMenu(null);
                    setGroupDmMenu({ dm, x: event.clientX, y: event.clientY });
                    return;
                  }
                  openUserMenu(event, dm.user, {
                    dmChannelId: dm.channelId,
                    dmPinned: dm.pinned,
                  });
                }}
              >
                {unread[dm.channelId]?.unread && <span className="unread-pill" />}
                <Avatar
                  className="tiny-avatar"
                  avatar={dm.user.avatar}
                  avatarUrl={dm.user.avatarUrl}
                  color={dm.user.color}
                />
                {dm.group ? (
                  <span className="dm-group-label">
                    <span className="truncate"><StyledText text={dm.user.displayName} /></span>
                    <small>{t("sidebar.groupMembers", { count: dm.group.members.length })}</small>
                  </span>
                ) : (
                <span className="flex items-center gap-1.5 min-w-0">
                  {/* Your own chat is just "My notes": the name plus "(Notes)" never fit. */}
                  <span className="truncate">
                    {isSelf ? t("sidebar.myNotes") : <StyledText text={dm.user.displayName} />}
                  </span>
                </span>
                )}
                {dm.pinned && (
                  <Pin size={11} className="dm-pinned-indicator text-[var(--lavender)] fill-[var(--lavender)] rotate-45 ml-auto flex-shrink-0" />
                )}
                {dm.group ? null : isSelf ? (
                  <StickyNote size={12} className="text-amber-400/80 ml-auto flex-shrink-0" />
                ) : (
                  hub.online.has(dm.user.id) && <i className="dm-online" />
                )}
                {voiceRooms[dm.channelId]?.length > 0 && (
                  <PhoneCall size={12} className="text-green-400 ml-auto animate-pulse" />
                )}
                {(unread[dm.channelId]?.count ?? 0) > 0 && (
                  <span className="mention-badge">
                    {unread[dm.channelId].count}
                  </span>
                )}
              </button>
              <div className="dm-row-actions">
                <button
                  type="button"
                  className={`dm-action-btn dm-pin-btn ${dm.pinned ? "is-pinned" : ""}`}
                  aria-label={dm.pinned ? t("sidebar.unpinWith", { name: dm.user.displayName }) : t("sidebar.pinWith", { name: dm.user.displayName })}
                  title={dm.pinned ? t("sidebar.unpin") : t("sidebar.pin")}
                  onClick={(e) => {
                    e.stopPropagation();
                    void togglePinDm(dm.channelId, !dm.pinned);
                  }}
                >
                  <Pin size={12} className={dm.pinned ? "fill-current" : ""} />
                </button>
                <button
                  type="button"
                  className="dm-action-btn dm-close"
                  aria-label={t("sidebar.closeWith", { name: dm.user.displayName })}
                  title={t("sidebar.closeHint")}
                  onClick={(e) => {
                    e.stopPropagation();
                    void setDmClosed(dm.channelId, true);
                  }}
                >
                  <X size={13} />
                </button>
              </div>
              </div>
            );
          })}
          {!visibleDms.length && (
            <p className="sidebar-empty">
              {t("sidebar.noDms")}
            </p>
          )}
        </nav>
      ) : simpleUi ? (
        <SimpleRooms channelLayout={channelLayout} renderChannel={renderChannel} renderTalkRoom={renderTalkRoom} />
      ) : (
        <nav className="channel-nav" aria-label={t("sidebar.channels")}>
          {/* Inside the list, so it scrolls away with the channels instead of staying pinned. */}
          {activeServer?.bannerUrl && (
            <div
              className="server-banner-header"
              style={{
                backgroundImage: `url(${activeServer.bannerUrl})`,
                backgroundSize: "cover",
                backgroundPosition: "center",
                height: "120px",
                width: "100%",
                flexShrink: 0,
              }}
            />
          )}
          <div className="section-label">
            <span>{t("sidebar.channels")}</span>
            {canManageChannels && (
              <span className="section-actions">
                <button
                  aria-label={t("sidebar.addCategory")}
                  title={t("sidebar.addCategory")}
                  onClick={() => void addCategory()}
                >
                  <ChevronDown size={14} /><Plus size={14} />
                </button>
                {/* One picker for all five kinds. Separate text/voice buttons
                    made the other three undiscoverable. */}
                <span className="channel-kind-picker">
                  <button
                    aria-label={t("sidebar.createChannel")}
                    title={t("sidebar.createChannel")}
                    aria-haspopup="menu"
                    aria-expanded={kindMenu?.categoryId === null}
                    onClick={() =>
                      setKindMenu(kindMenu?.categoryId === null ? null : { categoryId: null })
                    }
                  >
                    <Plus size={14} />
                  </button>
                  {kindMenu?.categoryId === null && renderKindMenu(null)}
                </span>
              </span>
            )}
          </div>

          <button
            type="button"
            className={`events-chip ${nextEvent && eventIsOpen(nextEvent) ? "is-open" : ""}`}
            onClick={() => setEventsOpen(true)}
            title={nextEvent ? `${nextEvent.title} · ${eventWhen(nextEvent)}` : t("sidebar.planEvent")}
          >
            <CalendarDays size={15} />
            {nextEvent ? (
              <span className="events-chip-text">
                <strong>{nextEvent.title}</strong>
                <small>{eventWhen(nextEvent)}</small>
              </span>
            ) : (
              <span className="events-chip-text">
                <strong>{t("sidebar.events")}</strong>
              </span>
            )}
            {serverEvents.length > 1 && <span className="events-chip-count">{serverEvents.length}</span>}
          </button>

          {/* Uncategorised channels sit above every category, Discord-style. */}
          <div className="category-body" {...categoryDropProps(null)}>
            {channelLayout.uncategorised.map((channel) => renderChannel(channel))}
          </div>

          {channelLayout.grouped.map(({ category, channels }) => {
            const collapsed = collapsedCats.has(category.id);
            return (
              <div className="category" key={category.id}>
                <div
                  className="category-head"
                  {...categoryDropProps(category.id)}
                >
                  <button
                    className="category-toggle"
                    onClick={() => toggleCategory(category.id)}
                    onContextMenu={(event) => {
                      event.preventDefault();
                      if (canManageChannels)
                        void renameCategory(category.id, category.name);
                    }}
                  >
                    <ChevronDown
                      size={14}
                      className={`cat-caret transition-transform ${collapsed ? "-rotate-90" : ""}`}
                    />
                    <span>{category.name}</span>
                  </button>
                  {canManageChannels && (
                    <span className="category-actions">
                      <span className="channel-kind-picker">
                        <button
                          aria-label={t("sidebar.addChannelTo", { name: category.name })}
                          title={t("sidebar.addChannelHere")}
                          aria-haspopup="menu"
                          aria-expanded={kindMenu?.categoryId === category.id}
                          onClick={() =>
                            setKindMenu(
                              kindMenu?.categoryId === category.id
                                ? null
                                : { categoryId: category.id },
                            )
                          }
                        >
                          +
                        </button>
                        {kindMenu?.categoryId === category.id && renderKindMenu(category.id)}
                      </span>
                      <button
                        className="category-delete"
                        aria-label={t("sidebar.deleteNamed", { name: category.name })}
                        title={t("sidebar.deleteCategory")}
                        onClick={() => void deleteCategory(category.id, category.name)}
                      >
                        ×
                      </button>
                    </span>
                  )}
                </div>
                {!collapsed && (
                  <div className="category-body" {...categoryDropProps(category.id)}>
                    {channels.map((channel) => renderChannel(channel))}
                    {!channels.length && (
                      <p className="category-empty">{t("sidebar.dragHere")}</p>
                    )}
                  </div>
                )}
              </div>
            );
          })}

        </nav>
      )}

      <WidgetArea area="sidebar-bottom" />

      {/* Synchronized Music Bar - sits on top of mini-voice-bar. The Music
          widget, when placed, already shows all of this. */}
      {roomPlayer?.track && !musicWidgetPlaced && (
        <MiniMusicBar
          state={roomPlayer}
          position={player.position}
          controllable
          onExpand={() => openMusicPlayer({ channelId: voice.channelId })}
          onToggle={() =>
            hub.send({
              t: "player",
              channelId: voice.channelId!,
              action: { name: "toggle" },
            })
          }
          onSeek={(positionMs) =>
            hub.send({
              t: "player",
              channelId: voice.channelId!,
              action: { name: "seek", positionMs },
            })
          }
          onSkip={() =>
            hub.send({
              t: "player",
              channelId: voice.channelId!,
              action: { name: "skip" },
            })
          }
        />
      )}

      {activeServer && !inDmHome && <GameServerWidget serverId={activeServer.id} />}

      {/* Mini voice bar - seamless top extension of discord-user-footer */}
      {voice.channelId && (
        <MiniVoiceBar
          voice={voice}
          roomName={
            servers.flatMap((s) => s.channels).find((c) => c.id === voice.channelId)?.name ||
            (dmCall && dmCall.channelId === voice.channelId
              ? dmCall.otherUser.displayName
              : t("sidebar.voiceConnected"))
          }
          soundboardServerId={
            servers.find((s) => s.channels.some((c) => c.id === voice.channelId))?.id || null
          }
          quickSoundboardOpen={quickSoundboardOpen}
          setQuickSoundboardOpen={setQuickSoundboardOpen}
          sidebarShareSetupOpen={sidebarShareSetupOpen}
          setSidebarShareSetupOpen={setSidebarShareSetupOpen}
          setStageChannelId={setStageChannelId}
          soundboardAllowed={voiceSoundboardAllowed}
          stageOpen={Boolean(stageChannelId) && stageChannelId === voice.channelId}
        />
      )}

      {user && (
        <UserFooter
          user={user}
          status={myStatus}
          customStatus={myCustomStatus || undefined}
          muted={voice.muted}
          deafened={voice.deafened}
          onToggleMute={voice.toggleMute}
          onToggleDeafen={voice.toggleDeafen}
          onOpenStatusMenu={() => setStatusOpen((o) => !o)}
          onOpenSettings={() => setSettingsOpen(true)}
          onOpenProfileSettings={() => setSettingsOpen(true)}
          onMicrophoneChange={() => void voice.switchMicrophone()}
        />
      )}

      {/* Sidebar Resize Handle (Desktop) */}
      <div
        className="sidebar-resize-handle"
        onMouseDown={onSidebarResizeDown}
        title={t("sidebar.resize")}
      />
    </aside>
  );
}

/** Simple interface: every room in two plain lists, Chat and Talk. */
function SimpleRooms({
  channelLayout,
  renderChannel,
  renderTalkRoom,
}: {
  channelLayout: { uncategorised: PublicChannel[]; grouped: { channels: PublicChannel[] }[] };
  renderChannel: (channel: PublicChannel) => React.JSX.Element;
  renderTalkRoom: (channel: PublicChannel) => React.JSX.Element;
}) {
  const { t } = useI18n();
  const all = [...channelLayout.uncategorised, ...channelLayout.grouped.flatMap((group) => group.channels)];
  const chat = all.filter((channel) => !channelKindInfo(channel.kind).appearsAsVoice);
  const talk = all.filter((channel) => channelKindInfo(channel.kind).appearsAsVoice);
  return (
    <nav className="channel-nav simple-rooms" aria-label={t("sidebar.channels")}>
      {chat.length > 0 && (
        <>
          <div className="simple-rooms-label"><MessageCircle size={16} aria-hidden="true" />{t("simple.chat")}</div>
          {chat.map((channel) => renderChannel(channel))}
        </>
      )}
      {talk.length > 0 && (
        <>
          <div className="simple-rooms-label"><Mic size={16} aria-hidden="true" />{t("simple.talk")}</div>
          {talk.map((channel) => renderTalkRoom(channel))}
        </>
      )}
    </nav>
  );
}

export function ThreadPanel({
  threadRoot,
  threadWidth,
  onThreadResizeDown,
  activeChannel,
  setThreadRoot,
  membersById,
  roleColorFor,
  user,
  openProfileByHandle,
  setLightboxImage,
  emojiMap,
  activeServer,
  openMentionedChannel,
  setLightbox,
  setPdfViewer,
  resolvedInvites,
  servers,
  setActiveServerId,
  joinServerDirect,
  threadMessages,
  applyTheme,
  threadBottomRef,
  sendThreadReply,
  threadDraft,
  setThreadDraft,
}: {
  threadRoot: Message | null;
  threadWidth: number;
  onThreadResizeDown: (e: React.MouseEvent) => void;
  activeChannel: PublicChannel | null;
  setThreadRoot: Dispatch<SetStateAction<Message | null>>;
  membersById: Map<string, Member>;
  roleColorFor: (member: Member | undefined) => string | null;
  user: PublicUser;
  openProfileByHandle: (handle: string) => void;
  setLightboxImage: (img: string | null) => void;
  emojiMap: Record<string, string>;
  activeServer: PublicServer | null;
  openMentionedChannel: (target: MentionChannel) => void;
  setLightbox: Dispatch<SetStateAction<{ images: string[]; index: number; } | null>>;
  setPdfViewer: Dispatch<SetStateAction<{ url: string; name: string; } | null>>;
  resolvedInvites: Record<string, ResolvedInvite>;
  servers: PublicServer[];
  setActiveServerId: Dispatch<SetStateAction<string | null>>;
  joinServerDirect: (rawInput?: string) => Promise<void>;
  threadMessages: Message[];
  applyTheme: (next: "cozy" | "legacy" | "light" | Theme) => void;
  threadBottomRef: RefObject<HTMLDivElement | null>;
  sendThreadReply: () => Promise<void>;
  threadDraft: string;
  setThreadDraft: Dispatch<SetStateAction<string>>;
}) {
  const { t } = useI18n();
  return (
    <>
      {threadRoot && (
        <aside
          className="thread-panel"
          aria-label={t("thread.label")}
          style={{ width: `${threadWidth}px` }}
        >
          {/* Resize handle for thread panel */}
          <div
            className="thread-resize-handle"
            onMouseDown={onThreadResizeDown}
            title={t("thread.resize")}
          />

          <header className="thread-head">
            <div className="thread-head-info">
              <div className="thread-head-title-row">
                <MessageSquare size={16} className="thread-icon" />
                <span className="thread-title">
                  {threadRoot.text?.slice(0, 36) || (threadRoot.image ? t("thread.image") : t("thread.label"))}
                </span>
              </div>
              <span className="thread-head-channel">
                #{activeChannel?.name || t("thread.channel")}
              </span>
            </div>
            <div className="thread-head-actions">
              <button
                type="button"
                className="thread-close-btn"
                onClick={() => setThreadRoot(null)}
                aria-label={t("thread.close")}
                title={t("thread.close")}
              >
                <X size={18} />
              </button>
            </div>
          </header>

          <div className="thread-body">
            <article className="message thread-root">
              <Avatar
                className="avatar"
                avatar={
                  (threadRoot.userId
                    ? membersById.get(threadRoot.userId)?.avatar
                    : null) || threadRoot.avatar
                }
                avatarUrl={
                  threadRoot.userId
                    ? membersById.get(threadRoot.userId)?.avatarUrl
                    : undefined
                }
                color={
                  (threadRoot.userId
                    ? membersById.get(threadRoot.userId)?.color
                    : null) || threadRoot.color
                }
              />
              <div className="message-body">
                <div className="message-meta">
                  <strong
                    style={{
                      color:
                        roleColorFor(
                          threadRoot.userId
                            ? membersById.get(threadRoot.userId)
                            : undefined,
                        ) || undefined,
                    }}
                  >
                    {threadRoot.author}
                  </strong>
                  <time title={formatClientDateTime(threadRoot.createdAt)}>
                    {formatClientTime(threadRoot.createdAt, threadRoot.time)}
                  </time>
                </div>
                <MessageBody
                  text={threadRoot.text}
                  selfHandle={user.username}
                  onMention={openProfileByHandle}
                  onImage={setLightboxImage}
                  emojis={emojiMap}
                  linkPreviews
                  channels={activeServer?.channels}
                  roles={activeServer?.roles}
                  onChannel={openMentionedChannel}
                />
                {(() => {
                  const allImages = [
                    threadRoot.image,
                    ...(threadRoot.images || []),
                  ].filter((img): img is string => typeof img === "string" && Boolean(img));
                  if (allImages.length === 0) return null;
                  return (
                    <ImageGallery
                      images={allImages}
                      onOpenLightbox={(imgs, idx) =>
                        setLightbox({ images: imgs, index: idx })
                      }
                    />
                  );
                })()}
                <MessageAttachmentFiles
                  files={threadRoot.files || threadRoot.file}
                  onPdf={(pdf) => setPdfViewer(pdf)}
                />
                {extractInviteCodes(threadRoot.text).map((code) => {
                  const inv = resolvedInvites[code];
                  if (!inv) return null;
                  const isCurrentlyMember = inv.server
                    ? servers.some((s) => s.id === inv.server?.id)
                    : false;
                  return (
                    <ServerInviteCard
                      key={code}
                      invite={inv}
                      isMember={isCurrentlyMember}
                      onJoin={() => {
                        if (isCurrentlyMember && inv.server) {
                          setActiveServerId(inv.server.id);
                        } else {
                          void joinServerDirect(code);
                        }
                      }}
                    />
                  );
                })}
              </div>
            </article>

            <div className="thread-divider">
              <span>{t("thread.replies", { count: threadMessages.length })}</span>
            </div>

            {threadMessages.length === 0 && (
              <div className="thread-empty-state">
                <MessageSquare size={24} className="thread-empty-icon" />
                <p>{t("thread.empty")}</p>
                <span>{t("thread.emptyHint")}</span>
              </div>
            )}

            {threadMessages.map((reply) => {
              const author = reply.userId
                ? membersById.get(reply.userId)
                : undefined;
              return (
                <article className="message thread-reply" key={reply.id}>
                  <Avatar
                    className="avatar"
                    avatar={author?.avatar || reply.avatar}
                    avatarUrl={author?.avatarUrl}
                    color={author?.color || reply.color}
                  />
                  <div className="message-body">
                    <div className="message-meta">
                      <strong
                        style={{ color: roleColorFor(author) || undefined }}
                      >
                        {author?.displayName || reply.author}
                      </strong>
                      <time title={formatClientDateTime(reply.createdAt)}>
                        {formatClientTime(reply.createdAt, reply.time)}
                      </time>
                    </div>
                    {reply.payload?.forwardedFrom ? (
                      <ForwardedMessageCard
                        data={reply.payload.forwardedFrom}
                        comment={reply.text}
                        selfHandle={user.username}
                        emojis={emojiMap}
                        onMention={openProfileByHandle}
                        onImage={setLightboxImage}
                        onPdf={setPdfViewer}
                        formatTime={(d) => formatClientTime(d, "")}
                      />
                    ) : (
                      <MessageBody
                        text={reply.text}
                        selfHandle={user.username}
                        onMention={openProfileByHandle}
                        onImage={setLightboxImage}
                        emojis={emojiMap}
                        linkPreviews
                        channels={activeServer?.channels}
                        roles={activeServer?.roles}
                        onChannel={openMentionedChannel}
                      />
                    )}
                    {reply.payload?.themeShare && (
                      <ThemeShareCard
                        theme={reply.payload.themeShare}
                        onApplyTheme={(th) => applyTheme(th)}
                      />
                    )}
                    {!reply.payload?.themeShare && reply.text?.includes("huddle-theme:v1:") && (() => {
                      const match = reply.text.match(/huddle-theme:v1:[a-zA-Z0-9+/=_-]+/);
                      if (!match) return null;
                      const parsed = importThemeCode(match[0]);
                      if (!parsed) return null;
                      return (
                        <ThemeShareCard
                          theme={parsed}
                          onApplyTheme={(th) => applyTheme(th)}
                        />
                      );
                    })()}
                    {(() => {
                      const allImages = [
                        reply.image,
                        ...(reply.images || []),
                      ].filter((img): img is string => typeof img === "string" && Boolean(img));
                      if (allImages.length === 0) return null;
                      return (
                        <ImageGallery
                          images={allImages}
                          onOpenLightbox={(imgs, idx) =>
                            setLightbox({ images: imgs, index: idx })
                          }
                        />
                      );
                    })()}
                    <MessageAttachmentFiles
                      files={reply.files || reply.file}
                      onPdf={(pdf) => setPdfViewer(pdf)}
                    />
                    {extractInviteCodes(reply.text).map((code) => {
                      const inv = resolvedInvites[code];
                      if (!inv) return null;
                      const isCurrentlyMember = inv.server
                        ? servers.some((s) => s.id === inv.server?.id)
                        : false;
                      return (
                        <ServerInviteCard
                          key={code}
                          invite={inv}
                          isMember={isCurrentlyMember}
                          onJoin={() => {
                            if (isCurrentlyMember && inv.server) {
                              setActiveServerId(inv.server.id);
                            } else {
                              void joinServerDirect(code);
                            }
                          }}
                        />
                      );
                    })}
                  </div>
                </article>
              );
            })}
            <div ref={threadBottomRef} />
          </div>

          <form
            className="thread-composer"
            onSubmit={(event) => {
              event.preventDefault();
              void sendThreadReply();
            }}
          >
            <div className="thread-composer-inner">
              <textarea
                value={threadDraft}
                rows={1}
                ref={(node) => {
                  if (node) fitComposer(node);
                }}
                placeholder={t("thread.placeholder")}
                aria-label={t("thread.replyLabel")}
                onChange={(event) => setThreadDraft(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && !event.shiftKey) {
                    event.preventDefault();
                    void sendThreadReply();
                  }
                }}
              />
              <button
                type="submit"
                className={`thread-send-btn ${threadDraft.trim() ? "can-send" : ""}`}
                disabled={!threadDraft.trim()}
                aria-label={t("thread.send")}
                title={t("thread.send")}
              >
                <Send size={15} />
              </button>
            </div>
          </form>
        </aside>
      )}
    </>
  );
}

export function MemberPanel({
  membersOpen,
  activeServer,
  inDmHome,
  activeChannelId,
  voice,
  collapsedGroups,
  onMembersResizeDown,
  msnTheme,
  setCollapsedGroups,
  voiceParticipants,
  currentVoiceChannel,
  sidebarShareSetupOpen,
  setSidebarShareSetupOpen,
  stageChannelId,
  setStageChannelId,
  memberFilterQuery,
  setMemberFilterQuery,
  userMenuHandlers,
  openProfile,
  queueHoverCard,
  roleColorFor,
  presenceOf,
  user,
  myCustomStatus,
  prefFor,
  hub,
  msnContacts,
  onlineMembers,
  offlineMembers,
  renameContactGroup,
  deleteContactGroup,
  createContactGroup,
  whatsNew,
  whatsNewPeople,
  setGlobalSearchOpen,
}: {
  membersOpen: boolean;
  inDmHome: boolean;
  activeChannelId: string | null;
  voice: VoiceApi;
  collapsedGroups: Record<string, boolean | undefined>;
  onMembersResizeDown: (e: React.MouseEvent) => void;
  msnTheme: boolean;
  setCollapsedGroups: Dispatch<SetStateAction<Record<string, boolean | undefined>>>;
  voiceParticipants: VoiceParticipant[];
  currentVoiceChannel: PublicChannel | undefined;
  sidebarShareSetupOpen: boolean;
  setSidebarShareSetupOpen: Dispatch<SetStateAction<boolean>>;
  stageChannelId: string | null;
  setStageChannelId: Dispatch<SetStateAction<string | null>>;
  memberFilterQuery: string;
  setMemberFilterQuery: Dispatch<SetStateAction<string>>;
  userMenuHandlers: (member: Member) => { onContextMenu: (event: MouseEvent) => void; onClick: (event: MouseEvent) => void; };
  openProfile: (member: Member, e?: React.MouseEvent) => void;
  queueHoverCard: (member: Member | null, anchor?: HTMLElement) => void;
  roleColorFor: (member: Member | undefined) => string | null;
  /** For role icons beside names. */
  activeServer?: PublicServer | null;
  presenceOf: (member: Member) => PresenceStatus | "offline";
  user: PublicUser;
  myCustomStatus: string | null;
  prefFor: (id: string) => VoicePref;
  hub: { send: (event: ClientEvent) => boolean; serverNow: () => number; connected: boolean; connectionId: string | null; session: number; online: Set<string>; voice: Record<string, VoiceParticipant[]>; players: Record<string, PlayerState>; recordings: Record<string, RecordingState>; forcedMutes: Set<string>; };
  msnContacts: { contacts: MsnContacts; update: (change: (current: MsnContacts) => MsnContacts) => void; };
  onlineMembers: Member[];
  offlineMembers: Member[];
  renameContactGroup: (groupId: string) => void;
  deleteContactGroup: (groupId: string) => void;
  createContactGroup: (thenPlace?: string) => void;
  whatsNew: { feed: WhatsNewEntry[]; clear: () => void; };
  whatsNewPeople: Member[];
  setGlobalSearchOpen: Dispatch<SetStateAction<boolean>>;
}) {
  const { t } = useI18n();
  return (
    <aside
      className={`member-panel ${membersOpen && !stageChannelId && !(inDmHome && !activeChannelId) ? "" : "closed"} ${
        voice.channelId && !collapsedGroups.voice ? "voice-panel-open" : ""
      }`}
    >
      {/* Resize handle for members panel (Desktop) */}
      <div
        className="member-resize-handle"
        onMouseDown={onMembersResizeDown}
        title={t("members.resize")}
      />

      <WidgetArea area="members-top" />

      {/* Outside MSN the sidebar voice bar already has these controls. */}
      {msnTheme && voice.channelId && (
        <>
          <div
            className={`member-panel-title voice-panel-title ${collapsedGroups.voice ? "msn-collapsed" : ""}`}
            role="button"
            tabIndex={0}
            aria-expanded={!collapsedGroups.voice}
            onClick={() => setCollapsedGroups((g) => ({ ...g, voice: !g.voice }))}
            onKeyDown={(event) => {
              if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                setCollapsedGroups((g) => ({ ...g, voice: !g.voice }));
              }
            }}
          >
            <span>{t("members.inVoice", { count: voiceParticipants.length })}</span>
          </div>
          {!collapsedGroups.voice && (
          <>
          <div className="voice-feature">
            <div className="voice-feature-avatars">
              {voiceParticipants.slice(0, 5).map((person) => (
                <Avatar
                  key={person.connectionId}
                  avatar={person.avatar}
                  avatarUrl={person.avatarUrl}
                  color={person.color}
                />
              ))}
            </div>
            <strong>{currentVoiceChannel?.name}</strong>
            <p>
              {voiceParticipants.length === 1
                ? t("members.justYou")
                : t("members.inRoom", { count: voiceParticipants.length })}
            </p>
            <div className="voice-controls">
              <button
                className={`mic-control ${voice.muted ? "muted" : ""}`}
                onClick={voice.toggleMute}
                disabled={voice.forcedMute}
              >
                {voice.forcedMute
                  ? t("members.serverMuted")
                  : voice.muted
                    ? t("members.muted")
                    : t("members.micOn")}
              </button>
              <button className="leave-outline" onClick={() => voice.leave()}>
                {t("members.leave")}
              </button>
            </div>
            <div className="screen-share-controls compact">
              <button
                className={voice.screenSharing ? "sharing" : sidebarShareSetupOpen ? "active" : ""}
                aria-expanded={!voice.screenSharing && sidebarShareSetupOpen}
                onClick={() =>
                  voice.screenSharing
                    ? voice.stopScreenShare()
                    : setSidebarShareSetupOpen((open) => !open)
                }
              >
                {voice.screenSharing
                  ? t("members.stopShare", { quality: screenQualityLabel(voice.screenQuality) })
                  : t("members.shareScreen")}
              </button>
              <button
                className={voice.cameraOn ? "sharing" : ""}
                onClick={() =>
                  voice.cameraOn ? voice.stopCamera() : void voice.startCamera()
                }
              >
                {voice.cameraOn ? t("members.cameraOff") : t("members.camera")}
              </button>
            </div>
            {sidebarShareSetupOpen && !voice.screenSharing && (
              <ScreenShareSetup
                className="screen-share-setup-inline"
                quality={voice.screenQuality}
                onQuality={voice.setScreenQuality}
                film={voice.screenFilm}
                onFilm={voice.setScreenFilm}
                audio={voice.screenShareAudio}
                onAudio={voice.setScreenShareAudio}
                onClose={() => setSidebarShareSetupOpen(false)}
                onStart={() => {
                  setSidebarShareSetupOpen(false);
                  void voice.startScreenShare(voice.screenQuality, voice.screenShareAudio, voice.screenFilm);
                }}
              />
            )}
          </div>

          {stageChannelId !== voice.channelId && voice.channelId && (
            <button
              type="button"
              className="open-stage-button"
              onClick={() => setStageChannelId(voice.channelId)}
            >
              {t("members.openCall")}
            </button>
          )}
          </>
          )}
        </>
      )}

      <div className="px-3 pt-2 pb-1">
        <div className="relative flex items-center">
          <input
            type="text"
            value={memberFilterQuery}
            onChange={(e) => setMemberFilterQuery(e.target.value)}
            placeholder={t("members.search")}
            className="w-full bg-white/[0.04] hover:bg-white/[0.06] focus:bg-white/[0.08] text-xs text-white placeholder-white/40 rounded-lg px-2.5 py-1.5 outline-none transition-colors border border-white/5 focus:border-[var(--lavender)]/50"
          />
          {memberFilterQuery && (
            <button
              type="button"
              onClick={() => setMemberFilterQuery("")}
              className="absolute right-2 text-white/40 hover:text-white text-xs px-1"
              title={t("members.clearSearch")}
            >
              ✕
            </button>
          )}
        </div>
      </div>

      {(() => {
        // One row per contact; Online and Not Online share it, and so do
        // the MSN theme's own groups.
        const row = (member: Member, offline: boolean) =>
          offline ? (
        <div
          className={`member offline-member clickable-name${nameplateClass(member.nameplate)}`}
          key={member.id}
          {...userMenuHandlers(member)}
          onClick={(event) => openProfile(member, event)}
            onMouseEnter={(event) => msnTheme && queueHoverCard(member, event.currentTarget)}
            onMouseLeave={() => msnTheme && queueHoverCard(null)}
        >
          <NameplateArt id={member.nameplate} />
          <Avatar
            className="member-avatar"
            avatar={member.avatar}
            avatarUrl={member.avatarUrl}
            color={member.color}
          >
            <AvatarDecoration id={member.avatarFrame} inChat />
          </Avatar>
          <div>
            <div className="member-name-line">
              <strong style={{ color: roleColorFor(member) || undefined }}>
                <StyledName name={member.displayName} style={member.profileStyle} />
              </strong>
              <RoleIcon member={member} server={activeServer} />
              <PrideBadges badges={member.prideBadges} mini />
              {activeUntil(member.timeoutUntil) && (
                <span
                  className="member-timeout-icon"
                  title={t("members.timedOutUntil", { when: formatClientDateTime(member.timeoutUntil!) })}
                  aria-label={t("members.timedOut")}
                >
                  <Timer size={12} />
                </span>
              )}
            </div>
          </div>
        </div>
          ) : (
        <div
          className={`member clickable-name${nameplateClass(member.nameplate)}`}
          key={member.id}
          {...userMenuHandlers(member)}
          onClick={(event) => openProfile(member, event)}
            onMouseEnter={(event) => msnTheme && queueHoverCard(member, event.currentTarget)}
            onMouseLeave={() => msnTheme && queueHoverCard(null)}
        >
          <NameplateArt id={member.nameplate} />
          <Avatar
            className="member-avatar"
            avatar={member.avatar}
            avatarUrl={member.avatarUrl}
            color={member.color}
          >
            <AvatarDecoration id={member.avatarFrame} inChat />
            <span
              className="presence-dot"
              title={t(
                PRESENCE[
                  (presenceOf(member) === "offline"
                    ? "invisible"
                    : presenceOf(member)) as PresenceStatus
                ].labelKey,
              )}
              style={{
                background:
                  presenceOf(member) === "offline"
                    ? PRESENCE.invisible.color
                    : PRESENCE[presenceOf(member) as PresenceStatus].color,
              }}
            />
          </Avatar>
          <div>
            <div className="member-name-line">
              <strong style={{ color: roleColorFor(member) || undefined }}>
                <StyledName name={member.displayName} style={member.profileStyle} />
              </strong>
              <RoleIcon member={member} server={activeServer} />
              <PrideBadges badges={member.prideBadges} mini />
              {activeUntil(member.timeoutUntil) && (
                <span
                  className="member-timeout-icon"
                  title={t("members.timedOutUntil", { when: formatClientDateTime(member.timeoutUntil!) })}
                  aria-label={t("members.timedOut")}
                >
                  <Timer size={12} />
                </span>
              )}
            </div>
            <span>
              <StyledText text={(member.id === user.id ? myCustomStatus : member.customStatus) ||
                memberActivityLine(member, t) ||
                (member.id === user.id
                  ? t("members.hereNow")
                  : prefFor(member.id).muted
                    ? t("members.mutedForYou")
                    : hub.forcedMutes.has(member.id)
                      ? t("members.serverMuted")
                      : t(PRESENCE[
                        (presenceOf(member) === "offline"
                          ? "invisible"
                          : presenceOf(member)) as PresenceStatus
                      ].labelKey))} />
            </span>
          </div>
        </div>
          );
        const placement = msnTheme ? msnContacts.contacts.placement : {};
        const groups = msnTheme ? msnContacts.contacts.groups : [];
        const unplaced = (list: Member[]) =>
          groups.length ? list.filter((m) => !groups.some((g) => g.id === placement[m.id])) : list;
        const looseOnline = unplaced(onlineMembers);
        const looseOffline = unplaced(offlineMembers);
        const header = (key: string, label: string, extraClass: string, tools?: ReactNode) => (
          <div
            className={`member-panel-title ${extraClass} ${msnTheme && collapsedGroups[key] ? "msn-collapsed" : ""}`}
            role={msnTheme ? "button" : undefined}
            tabIndex={msnTheme ? 0 : undefined}
            aria-expanded={msnTheme ? !collapsedGroups[key] : undefined}
            onClick={() => msnTheme && setCollapsedGroups((g) => ({ ...g, [key]: !g[key] }))}
            onKeyDown={(event) => {
              if (msnTheme && (event.key === "Enter" || event.key === " ")) {
                event.preventDefault();
                setCollapsedGroups((g) => ({ ...g, [key]: !g[key] }));
              }
            }}
          >
            <span>{label}</span>
            {tools}
          </div>
        );
        // MSN groups stop growing at about ten contacts and scroll instead.
        const rows = (nodes: ReactNode) =>
          msnTheme ? <div className="msn-contact-scroll">{nodes}</div> : nodes;
        return (
          <>
            {groups.map((group) => {
              const inGroupOnline = onlineMembers.filter((m) => placement[m.id] === group.id);
              const inGroupOffline = offlineMembers.filter((m) => placement[m.id] === group.id);
              return (
                <div key={group.id} className="msn-contact-group">
                  {header(
                    `group:${group.id}`,
                    `${group.name} (${inGroupOnline.length}/${inGroupOnline.length + inGroupOffline.length})`,
                    "msn-group-title",
                    <span className="msn-group-tools" onClick={(event) => event.stopPropagation()}>
                      <button type="button" title={t("members.renameGroup")} onClick={() => renameContactGroup(group.id)}>
                        ✎
                      </button>
                      <button type="button" title={t("members.deleteGroup")} onClick={() => deleteContactGroup(group.id)}>
                        ×
                      </button>
                    </span>,
                  )}
                  {!collapsedGroups[`group:${group.id}`] &&
                    rows(
                      <>
                        {inGroupOnline.map((member) => row(member, false))}
                        {inGroupOffline.map((member) => row(member, true))}
                      </>,
                    )}
                </div>
              );
            })}
            {header(
              "online",
              msnTheme
                ? t("members.msnOnline", { count: looseOnline.length })
                : t("members.online", { count: looseOnline.length }),
              "online-title",
            )}
            {!(msnTheme && collapsedGroups.online) && rows(looseOnline.map((member) => row(member, false)))}
            {header(
              "offline",
              msnTheme
                ? t("members.msnOffline", { count: looseOffline.length })
                : t("members.offline", { count: looseOffline.length }),
              "offline-title",
            )}
            {!(msnTheme && collapsedGroups.offline) && rows(looseOffline.map((member) => row(member, true)))}
            {msnTheme && (
              <button type="button" className="msn-add-group" onClick={() => createContactGroup()}>
                {t("members.createGroup")}
              </button>
            )}
          </>
        );
      })()}
      {msnTheme && (
        <MsnWhatsNew
          feed={whatsNew.feed}
          onClear={whatsNew.clear}
          onOpen={(id) => {
            const person = whatsNewPeople.find((p) => p.id === id);
            if (person) openProfile(person);
          }}
        />
      )}
      {msnTheme && <MsnAdBanner onClick={() => setGlobalSearchOpen(true)} />}
    </aside>
  );
}
