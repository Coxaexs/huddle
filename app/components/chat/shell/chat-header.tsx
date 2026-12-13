"use client";

import { useModuleOn } from "@/app/lib/modules";
import { WidgetArea } from "../../widgets/widget-area";
import type { VoiceApi } from "../../../hooks/use-voice";
import type { PublicChannel } from "@/lib/servers";
import { ArrowUpToLine, Search, Pin, Bookmark, Settings, Users, Menu, MoreHorizontal, Pencil, StickyNote, Volume1, Volume2, VolumeX, PhoneCall, Video, UserPlus, AtSign, Monitor, Maximize2, ExternalLink, LogOut, MessageCircle, Award, Megaphone, X, CircleHelp } from "lucide-react";
import { requestHelp } from "@/app/lib/help-request";
import { Avatar } from "../../avatar";
import { DmE2eeBadge } from "../dm-e2ee-badge";
import { FollowChannelDialog } from "../../follow-channel-dialog";
import { type DmSummary } from "../../../lib/chat/types";
import { channelKindIcon } from "../channel-kind";
import { Icon } from "../icon-button";
import { openAchievements } from "../../../lib/achievement-client";
import { nextScreenQuality, screenQualityLabel } from "../../../hooks/use-voice";
import { useEffect, useRef, useState, type Dispatch, type SetStateAction } from "react";
import type { VoiceParticipant } from "@/lib/protocol";
import type { Battlemap } from "@/lib/battlemap";
import { useI18n } from "@/app/lib/i18n-context";
import { useUiMode } from "@/app/lib/ui-mode";
import type { Member } from "@/lib/users";
import { HeaderFaces } from "./simple-parts";
import { useToolbar } from "../../widgets/toolbar";
import { useDismiss } from "../../../hooks/use-dismiss";
import { SecondScreenTrigger, type SecondScreenTriggerHandle } from "../../second-screen/second-screen-launcher";

export function ChatHeader({
  setMobileNav,
  stageChannel,
  inDmHome,
  isSelfDm,
  activeChannel,
  activeServerName,
  channelTitle,
  activeScreenShare,
  voiceParticipants,
  activeDm,
  currentUserId,
  voice,
  streamPreferenceFor,
  toggleStreamMute,
  setStreamVolume,
  setStageChannelId,
  setPipDismissed,
  voiceViewMode,
  setVoiceViewMode,
  battlemap,
  openBattlemap,
  closeBattlemap,
  togglePinDm,
  setGroupDialog,
  renameGroupDm,
  leaveGroupDm,
  activeChannelId,
  dmCall,
  voiceRooms,
  setDmCall,
  startDmCall,
  setGlobalSearchOpen,
  searchOpen,
  setSearchOpen,
  searchQuery,
  setSearchQuery,
  runSearch,
  setSearchResults,
  mentionsOpen,
  unreadMentionTotal,
  setMentionsOpen,
  pinsOpen,
  setPinsOpen,
  savedOpen,
  setSavedOpen,
  loadSaved,
  msnTheme,
  setSettingsOpen,
  membersOpen,
  setMembersOpen,
  voiceChatOpen,
  setVoiceChatOpen,
  onlineFaces = [],
  onInvite = null,
  tabletopDock = null,
}: {
  setMobileNav: Dispatch<SetStateAction<boolean>>;
  stageChannel: PublicChannel | null;
  inDmHome: boolean;
  isSelfDm: boolean;
  activeChannel: PublicChannel | null;
  activeServerName: string;
  channelTitle: string;
  activeScreenShare: { streamerName: string; isScreen: boolean; streamId?: string; participantId?: string; self?: boolean; } | null;
  voiceParticipants: VoiceParticipant[];
  activeDm: DmSummary | null;
  currentUserId?: string;
  voice: VoiceApi;
  streamPreferenceFor: (streamId: string, userId?: string) => { volume: number; muted: boolean; };
  toggleStreamMute: (streamId: string, userId: string | undefined) => void;
  setStreamVolume: (streamId: string, userId: string | undefined, volume: number) => void;
  setStageChannelId: Dispatch<SetStateAction<string | null>>;
  setPipDismissed: Dispatch<SetStateAction<boolean>>;
  voiceViewMode: "map" | "grid" | "table";
  setVoiceViewMode: Dispatch<SetStateAction<"map" | "grid" | "table">>;
  battlemap: Battlemap | null;
  openBattlemap: () => void;
  closeBattlemap: () => void;
  togglePinDm: (channelId: string, pinned: boolean) => Promise<void>;
  setGroupDialog: Dispatch<SetStateAction<{ mode: "create"; } | { mode: "add"; channelId: string; } | null>>;
  renameGroupDm: (dm: DmSummary) => void;
  leaveGroupDm: (dm: DmSummary) => void;
  activeChannelId: string | null;
  dmCall: { channelId: string; otherUser: { id: string; displayName: string; avatar?: string; avatarUrl?: string | null; color?: string; }; status: "calling" | "connected"; startTime: number; isVideo?: boolean; seenOther?: boolean; } | null;
  voiceRooms: Record<string, VoiceParticipant[]>;
  setDmCall: Dispatch<SetStateAction<{ channelId: string; otherUser: { id: string; displayName: string; avatar?: string; avatarUrl?: string | null; color?: string; }; status: "calling" | "connected"; startTime: number; isVideo?: boolean; seenOther?: boolean; } | null>>;
  startDmCall: (video?: boolean) => void;
  setGlobalSearchOpen: Dispatch<SetStateAction<boolean>>;
  searchOpen: boolean;
  setSearchOpen: Dispatch<SetStateAction<boolean>>;
  searchQuery: string;
  setSearchQuery: Dispatch<SetStateAction<string>>;
  runSearch: (query: string) => void;
  setSearchResults: Dispatch<SetStateAction<{ id: string; channelId: string; channelName: string; author: string; snippet: string; }[]>>;
  mentionsOpen: boolean;
  unreadMentionTotal: number;
  setMentionsOpen: Dispatch<SetStateAction<boolean>>;
  pinsOpen: boolean;
  setPinsOpen: Dispatch<SetStateAction<boolean>>;
  savedOpen: boolean;
  setSavedOpen: Dispatch<SetStateAction<boolean>>;
  loadSaved: () => Promise<void>;
  msnTheme: boolean;
  setSettingsOpen: Dispatch<SetStateAction<boolean>>;
  membersOpen: boolean;
  setMembersOpen: Dispatch<SetStateAction<boolean>>;
  voiceChatOpen: boolean;
  setVoiceChatOpen: (open: boolean) => void;
  /** Simple interface: a few online members' faces stand in for the member-list button. */
  onlineFaces?: Member[];
  onInvite?: (() => void) | null;
  tabletopDock?: import("react").ReactNode;
}) {
  const dndOn = useModuleOn("dnd");
  const achievementsOn = useModuleOn("achievements");
  const { t } = useI18n();
  // Simple interface in a server's chat room: name, faces, Invite and "More".
  const simpleUi = useUiMode() === "simple";
  const simpleHeader = simpleUi && !inDmHome && !stageChannel;
  // In a call too, search and the member list wait behind "More".
  const simpleTools = simpleUi && !inDmHome;
  // Customize → Buttons: their order, and the ones moved into "More".
  const tb = useToolbar("header");
  const anyHidden = [...(onInvite && !inDmHome ? ["invite"] : []), "secondScreen", "search", "mentions", "pins", "saved", ...(achievementsOn ? ["achievements"] : []), "members", "help"].some(tb.hidden);
  // Phones keep only the essentials in the header; the rest sit behind "More".
  const [moreOpen, setMoreOpen] = useState(false);
  /** The Follow dialog of an announcement channel. */
  const [followOpen, setFollowOpen] = useState(false);
  const moreRef = useRef<HTMLDivElement>(null);
  const secondScreenRef = useRef<SecondScreenTriggerHandle>(null);
  useDismiss(moreOpen, () => setMoreOpen(false), moreRef);
  const pick = (action: () => void) => () => {
    setMoreOpen(false);
    action();
  };
  const toggleSaved = () => {
    setSavedOpen((open) => !open);
    void loadSaved();
  };
  return (
    <header className="chat-header">
            <button
              className="mobile-menu"
              aria-label={t("header.openChannels")}
              onClick={() => setMobileNav((open) => !open)}
            >
              <Menu size={20} />
            </button>
            <span className="big-hash">
              {stageChannel ? (
                channelKindIcon(stageChannel.kind, 20)
              ) : inDmHome ? (
                isSelfDm ? (
                  <StickyNote size={20} />
                ) : activeDm ? (
                  <Avatar
                    size={22}
                    avatar={activeDm.user.avatar}
                    avatarUrl={activeDm.user.avatarUrl}
                    color={activeDm.user.color}
                  />
                ) : (
                  <AtSign size={20} />
                )
              ) : (
                channelKindIcon(activeChannel?.kind ?? "text", 20)
              )}
            </span>
            <div className="channel-heading min-w-0 flex items-center gap-2">
              <strong className="truncate flex-shrink-0 max-w-full">{stageChannel ? stageChannel.name : channelTitle}</strong>
              {stageChannel && activeScreenShare && (
                <>
                  <span className="voice-stage-topbar-divider text-[var(--muted)]/40 font-light select-none">/</span>
                  <div className="voice-stage-stream-badge flex items-center gap-1.5 px-2 py-0.5 rounded-md bg-[var(--line)] text-xs text-[var(--ink)] font-semibold truncate">
                    <Monitor size={13} className="text-[var(--lavender)] flex-shrink-0" />
                    <span className="truncate">{t("header.screenShare", { streamerName: activeScreenShare.streamerName })}</span>
                  </div>
                </>
              )}
              {(() => {
                const topicText = stageChannel
                  ? `· ${t("header.inCall", { count: voiceParticipants.length })}`
                  : inDmHome
                    ? activeDm
                      ? isSelfDm
                        ? t("header.dmNotes")
                        : activeDm.group
                          ? t("header.dmGroupMembers", { count: activeDm.group.members.length })
                          : ""
                      : t("header.pickConversation")
                    : activeChannel?.topic?.trim() ||
                      (!activeChannel ? t("header.createChannelHint") : "");
                return topicText ? (
                  <span className="channel-topic text-xs text-[var(--muted)] whitespace-nowrap truncate min-w-0" title={topicText}>
                    {topicText}
                  </span>
                ) : null;
              })()}
              {!stageChannel && inDmHome && activeDm && (
                <DmE2eeBadge channelId={activeDm.channelId} userId={currentUserId} />
              )}
            </div>
            <div className="header-actions items-center" {...tb.bar()}>
              <WidgetArea area="header" />
              {stageChannel && (
                <div className="voice-stage-header-controls flex items-center gap-2 mr-1 flex-shrink-0">
                  {activeScreenShare && (
                    <>
                      <div className="voice-stream-quality-pill flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-[var(--panel)] border border-[var(--line)] shadow-sm">
                        <button
                          type="button"
                          className="voice-quality-btn text-[11px] font-bold text-[var(--ink)] hover:text-[var(--lavender)] transition-colors cursor-pointer"
                          title={t("header.cycleQuality")}
                          onClick={() => {
                            const nextQ = nextScreenQuality(voice.screenQuality);
                            voice.setScreenQuality(nextQ);
                          }}
                        >
                          {screenQualityLabel(voice.screenQuality)}
                        </button>
                        <span className="voice-live-badge-red text-[10px] font-black uppercase tracking-wider px-1.5 py-0.5 rounded bg-[#ed4245] text-white">
                          {t("header.live")}
                        </span>
                      </div>

                      {/* Streamer Audio Mute Toggle (if you are sharing screen) */}
                      {(activeScreenShare.self || voice.screenSharing) && (
                        <button
                          type="button"
                          className={`voice-stage-topbar-btn ${voice.screenAudioMuted ? "text-amber-400 bg-amber-500/10" : ""}`}
                          onClick={voice.toggleScreenAudio}
                          title={voice.screenAudioMuted ? t("header.streamAudioMuted") : t("header.muteStreamAudio")}
                        >
                          {voice.screenAudioMuted ? <VolumeX size={15} /> : <Volume2 size={15} />}
                        </button>
                      )}

                      {/* Watcher Stream Audio Volume Slider (if watching someone else) */}
                      {!(activeScreenShare.self || voice.screenSharing) && (
                        (() => {
                          const sId = activeScreenShare.streamId || "";
                          const pId = activeScreenShare.participantId;
                          const pref = streamPreferenceFor(sId, pId);
                          return (
                            <div className="voice-stream-volume-pill flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-[var(--panel)] border border-[var(--line)] shadow-sm">
                              <button
                                type="button"
                                className="hover:text-[var(--lavender)] transition-colors cursor-pointer p-0.5"
                                onClick={() => toggleStreamMute(sId, pId)}
                                title={pref.muted ? t("header.unmuteStreamAudio") : t("header.streamAudioVolume", { volume: pref.volume })}
                              >
                                {pref.muted || pref.volume === 0 ? (
                                  <VolumeX size={14} className="text-rose-400" />
                                ) : pref.volume < 50 ? (
                                  <Volume1 size={14} />
                                ) : (
                                  <Volume2 size={14} />
                                )}
                              </button>
                              <input
                                type="range"
                                min={0}
                                max={200}
                                step={1}
                                value={pref.muted ? 0 : pref.volume}
                                onChange={(e) => setStreamVolume(sId, pId, Number(e.target.value))}
                                className="w-16 accent-[var(--lavender)] h-1 cursor-pointer"
                                title={t("header.streamVolume", { volume: pref.muted ? 0 : pref.volume })}
                              />
                              <span className="text-[11px] font-mono text-[var(--ink)] w-7 text-right select-none">
                                {pref.muted ? "0%" : `${pref.volume}%`}
                              </span>
                            </div>
                          );
                        })()
                      )}

              <SecondScreenTrigger
                        activeChannelId={activeChannelId}
                        activeChannelName={stageChannel.name}
                        voiceChannelId={stageChannel.id}
                        voiceChannelName={stageChannel.name}
                        hasActiveScreenShare={Boolean(activeScreenShare)}
                        hasBattlemap={Boolean(battlemap)}
                        stageQuickCast
                      />
                      <button
                        type="button"
                        className="voice-stage-topbar-btn"
                        onClick={() => {
                          setStageChannelId(null);
                          setPipDismissed(false);
                        }}
                        title={t("header.popOutPreview")}
                      >
                        <ExternalLink size={15} />
                      </button>
                    </>
                  )}

                  <div className="voice-view-switcher">
                    {(["grid", "table", "map"] as const).filter((mode) => mode !== "map" || dndOn || battlemap).map((mode) => (
                      <button
                        key={mode}
                        type="button"
                        className={`voice-view-pill ${voiceViewMode === mode ? "active" : ""}`}
                        onClick={() => {
                          setVoiceViewMode(mode);
                          if (mode === "map" && !battlemap) {
                            void openBattlemap();
                          } else if (mode !== "map" && battlemap) {
                            closeBattlemap();
                          }
                        }}
                      >
                        {t(`header.view.${mode}` as const)}
                      </button>
                    ))}
                  </div>

                  {stageChannel.serverId && (
                    <button
                      type="button"
                      className={`voice-stage-topbar-btn ${voiceChatOpen ? "active" : ""}`}
                      onClick={() => setVoiceChatOpen(!voiceChatOpen)}
                      title={voiceChatOpen ? t("header.hideChat") : t("header.showChat")}
                      aria-label={voiceChatOpen ? t("header.hideChat") : t("header.showChat")}
                      aria-pressed={voiceChatOpen}
                    >
                      <MessageCircle size={16} />
                    </button>
                  )}

                  <div className="w-[1px] h-5 bg-[var(--line)] mx-1 opacity-60 flex-shrink-0" />
                </div>
              )}
              {inDmHome && activeDm?.group && (
                <div className="dm-call-actions">
                  <button
                    type="button"
                    className={`dm-call-btn flex items-center gap-1.5 ${activeDm.pinned ? "active" : ""}`}
                    onClick={() => void togglePinDm(activeDm.channelId, !activeDm.pinned)}
                    title={activeDm.pinned ? t("header.unpinGroup") : t("header.pinGroup")}
                  >
                    <ArrowUpToLine size={15} className={activeDm.pinned ? "text-[var(--lavender)]" : ""} />
                    <span>{activeDm.pinned ? t("header.pinned") : t("header.pin")}</span>
                  </button>
                  <button
                    type="button"
                    className="dm-call-btn flex items-center gap-1.5"
                    onClick={() => setGroupDialog({ mode: "add", channelId: activeDm.channelId })}
                    title={t("header.addFriendsToGroup")}
                  >
                    <UserPlus size={15} /> {t("header.add")}
                  </button>
                  <button
                    type="button"
                    className="dm-call-btn flex items-center gap-1.5"
                    onClick={() => renameGroupDm(activeDm)}
                    title={t("header.renameGroup")}
                  >
                    <Pencil size={15} />
                  </button>
                  <button
                    type="button"
                    className="dm-call-btn flex items-center gap-1.5"
                    onClick={() => leaveGroupDm(activeDm)}
                    title={t("header.leaveGroup")}
                  >
                    <LogOut size={15} />
                  </button>
                </div>
              )}
              {inDmHome && activeChannelId && activeDm && !activeDm.group && (
                <div className="dm-call-actions">
                  <button
                    type="button"
                    className={`dm-call-btn flex items-center gap-1.5 ${activeDm.pinned ? "active" : ""}`}
                    onClick={() => void togglePinDm(activeDm.channelId, !activeDm.pinned)}
                    title={activeDm.pinned ? t("header.unpinConversation") : t("header.pinConversation")}
                  >
                    <ArrowUpToLine size={15} className={activeDm.pinned ? "text-[var(--lavender)]" : ""} />
                    <span>{activeDm.pinned ? t("header.pinned") : t("header.pin")}</span>
                  </button>
                  {!isSelfDm && (
                    dmCall && dmCall.channelId === activeChannelId ? (
                      <button
                        type="button"
                        className="dm-call-btn flex items-center gap-1.5"
                        onClick={() => setStageChannelId(activeChannelId)}
                        title={t("header.openFullCallView")}
                      >
                        <Maximize2 size={15} /> {t("header.callView")}
                      </button>
                    ) : voiceRooms[activeChannelId]?.length > 0 && voice.channelId !== activeChannelId ? (
                      <button
                        type="button"
                        className="dm-join-call-btn flex items-center gap-1.5"
                        onClick={() => {
                          void voice.join(activeChannelId);
                          if (activeDm) {
                            setDmCall({
                              channelId: activeChannelId,
                              otherUser: activeDm.user,
                              status: "connected",
                              startTime: Date.now(),
                            });
                          }
                        }}
                        title={t("header.joinOngoingCall")}
                      >
                        <PhoneCall size={15} /> {t("header.joinCall")}
                      </button>
                    ) : (
                      <>
                        <button
                          type="button"
                          className="dm-call-btn flex items-center gap-1.5"
                          onClick={() => startDmCall(false)}
                          title={t("header.startVoiceCall")}
                        >
                          <PhoneCall size={15} /> {t("header.startCall")}
                        </button>
                        <button
                          type="button"
                          className="dm-call-btn flex items-center gap-1.5"
                          onClick={() => startDmCall(true)}
                          title={t("header.startVideoCall")}
                        >
                          <Video size={15} /> {t("header.videoCall")}
                        </button>
                      </>
                    )
                  )}
                </div>
              )}
              {simpleHeader && (
                <HeaderFaces online={onlineFaces} onFaces={() => setMembersOpen((open) => !open)} onInvite={onInvite} />
              )}
              {!inDmHome && !simpleHeader && onInvite && (
                <span className="header-extra">
                  <Icon label={t("simple.invite")} onClick={onInvite} tb={tb.item("invite")}>
                    <UserPlus size={18} />
                  </Icon>
                </span>
              )}

              {tabletopDock}

              <SecondScreenTrigger
                launcherRef={secondScreenRef}
                tb={tb.item("secondScreen")}
                activeChannelId={activeChannelId}
                activeChannelName={stageChannel ? stageChannel.name : channelTitle}
                voiceChannelId={stageChannel?.id || voice.channelId || null}
                voiceChannelName={stageChannel?.name || (voice.channelId ? "Active voice call" : null)}
                hasActiveScreenShare={Boolean(activeScreenShare)}
                hasBattlemap={Boolean(battlemap)}
              />
              {(!simpleTools || unreadMentionTotal > 0) && (
                <Icon
                  label={t("header.mentions")}
                  active={mentionsOpen}
                  badge={unreadMentionTotal}
                  onClick={() => setMentionsOpen((open) => !open)}
                  tb={tb.item("mentions")}
                >
                  <AtSign size={18} />
                </Icon>
              )}
              <span className="header-extra">
                {!inDmHome && activeChannel?.kind === "announcement" && (
                  <Icon label={t("header.followChannel")} active={followOpen} onClick={() => setFollowOpen(true)}>
                    <Megaphone size={18} />
                  </Icon>
                )}
                {followOpen && activeChannel && (
                  <FollowChannelDialog
                    channelId={activeChannel.id}
                    channelName={activeChannel.name}
                    onClose={() => setFollowOpen(false)}
                  />
                )}
                <Icon
                  label={t("header.pinnedMessages")}
                  active={pinsOpen}
                  onClick={() => setPinsOpen((open) => !open)}
                  tb={tb.item("pins")}
                >
                  <Pin size={18} />
                </Icon>
                <Icon label={t("header.savedMessages")} active={savedOpen} onClick={toggleSaved} tb={tb.item("saved")}>
                  <Bookmark size={18} />
                </Icon>
                {achievementsOn && (
                  <Icon
                    label={t("header.achievements")}
                    onClick={() => openAchievements()}
                    tb={tb.item("achievements")}
                  >
                    <Award size={18} />
                  </Icon>
                )}
                <span className="header-help">
                  <Icon label={t("help.title")} onClick={requestHelp} tb={tb.item("help")}>
                    <CircleHelp size={18} />
                  </Icon>
                </span>
              </span>
              {/* Settings already lives in the user footer; MSN shows it as "Options". */}
              {msnTheme && (
                <Icon label={t("common.settings")} onClick={() => setSettingsOpen(true)}>
                  <Settings size={18} />
                </Icon>
              )}
              {/* Your notes have nobody else in them to list. */}
              {!simpleTools && !isSelfDm && (
                <Icon
                  label={t("header.toggleMemberList")}
                  active={membersOpen}
                  onClick={() => setMembersOpen((open) => !open)}
                  tb={tb.item("members")}
                >
                  <Users size={18} />
                </Icon>
              )}
              {!simpleTools && (
                <div className="header-search-box">
                  <input
                    type="text"
                    value={searchQuery}
                    placeholder={
                      inDmHome
                        ? t("chatExtra.searchIn", { name: channelTitle })
                        : t("chatExtra.searchIn", { name: activeServerName || channelTitle })
                    }
                    aria-label={t("header.searchMessages")}
                    onFocus={() => {
                      if (searchQuery.trim()) setSearchOpen(true);
                    }}
                    onChange={(event) => {
                      const val = event.target.value;
                      setSearchOpen(true);
                      void runSearch(val);
                    }}
                    onKeyDown={(event) => {
                      if (event.key === "Escape") {
                        setSearchOpen(false);
                        setSearchQuery("");
                        setSearchResults([]);
                        event.currentTarget.blur();
                      }
                    }}
                  />
                  {searchQuery || searchOpen ? (
                    <button
                      type="button"
                      className="header-search-icon-btn"
                      aria-label="Clear search"
                      onClick={() => {
                        setSearchOpen(false);
                        setSearchQuery("");
                        setSearchResults([]);
                      }}
                    >
                      <X size={14} />
                    </button>
                  ) : (
                    <span className="header-search-icon" aria-hidden="true">
                      <Search size={14} />
                    </span>
                  )}
                </div>
              )}
              {/* Simple mode hides the icon row, but new people need Help most; phones keep it in More. */}
              {simpleTools && (
                <span className="header-help-simple">
                  <Icon label={t("help.title")} onClick={requestHelp}>
                    <CircleHelp size={18} />
                  </Icon>
                </span>
              )}
              <div className={`header-more ${anyHidden ? "has-hidden" : ""}`} ref={moreRef}>
                <Icon label={t("header.more")} active={moreOpen} onClick={() => setMoreOpen((open) => !open)}>
                  <MoreHorizontal size={18} />
                </Icon>
                {moreOpen && (
                  <div className="header-more-menu" role="menu">
                    {/* On desktop the menu lists only what was moved out of the bar (tb-in-bar hides the rest). */}
                    {!inDmHome && (
                      <button type="button" role="menuitem" className={simpleTools ? "" : tb.hidden("search") ? "tb-moved" : "tb-in-bar"} onClick={pick(() => setSearchOpen((open) => !open))}>
                        <Search size={18} /> {t("header.searchMessages")}
                      </button>
                    )}
                    {(simpleTools || tb.hidden("mentions")) && (
                      <button type="button" role="menuitem" className={simpleTools ? "" : "tb-moved"} onClick={pick(() => setMentionsOpen((open) => !open))}>
                        <AtSign size={18} /> {t("header.mentions")}
                      </button>
                    )}
                    {(simpleTools || tb.hidden("members")) && !isSelfDm && (
                      <button type="button" role="menuitem" className={simpleTools ? "" : "tb-moved"} onClick={pick(() => setMembersOpen((open) => !open))}>
                        <Users size={18} /> {t("header.toggleMemberList")}
                      </button>
                    )}
                    {!inDmHome && onInvite && (
                      <button type="button" role="menuitem" className={tb.hidden("invite") ? "tb-moved" : "tb-in-bar"} onClick={pick(onInvite)}>
                        <UserPlus size={18} /> {t("simple.invite")}
                      </button>
                    )}
                    <button type="button" role="menuitem" className={tb.hidden("secondScreen") ? "tb-moved" : "tb-in-bar"} onClick={pick(() => secondScreenRef.current?.open())}>
                      <Monitor size={18} /> {t("tb.header.secondScreen")}
                    </button>
                    <button type="button" role="menuitem" className={tb.hidden("pins") ? "tb-moved" : "tb-in-bar"} onClick={pick(() => setPinsOpen((open) => !open))}>
                      <Pin size={18} /> {t("header.pinnedMessages")}
                    </button>
                    <button type="button" role="menuitem" className={tb.hidden("saved") ? "tb-moved" : "tb-in-bar"} onClick={pick(toggleSaved)}>
                      <Bookmark size={18} /> {t("header.savedMessages")}
                    </button>
                    {achievementsOn && (
<button type="button" role="menuitem" className={tb.hidden("achievements") ? "tb-moved" : "tb-in-bar"} onClick={pick(() => openAchievements())}>
                      <Award size={18} /> {t("header.achievements")}
                    </button>
)}
                    <button type="button" role="menuitem" className={simpleTools ? "" : tb.hidden("help") ? "tb-moved" : "tb-in-bar"} onClick={pick(requestHelp)}>
                      <CircleHelp size={18} /> {t("help.title")}
                    </button>
                    <button type="button" role="menuitem" className="tb-in-bar" onClick={pick(() => setSettingsOpen(true))}>
                      <Settings size={18} /> {t("common.settings")}
                    </button>
                  </div>
                )}
              </div>
            </div>
          </header>
  );
}
