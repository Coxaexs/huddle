import { MsnDisplayPictures } from "../../msn-chrome";
import { apiFetch } from "../../../lib/client";
import { GAME_INFO } from "@/lib/games";
import { channelKindInfo } from "@/lib/channel-kinds";
import { hasPermission, Permission } from "@/lib/permissions";
import { ChevronDown } from "lucide-react";
import { SessionNotesBanner } from "../../session-notes-banner";
import { DiceOverlay } from "../../dice-overlay-lazy";
import { StyledText } from "../../message-body";
import { ForumBoard } from "../../forum-board";
import { VoiceChatPanel } from "../../voice-chat-panel";
import { FriendsView } from "../../friends-view";
import { LiveRecordingDirector } from "./live-speaking";
import { SearchPanel, SavedPanel, MentionsPanel, PinsPanel } from "./side-panels";
import { DmCallView } from "./dm-call-view";
import { MessageList } from "./message-list";
import { Composer } from "./composer";
import { SimpleTips } from "./simple-parts";
import { NotifyPrompt } from "../../notify-prompt";
import { ChatHeader } from "./chat-header";
import type { ShellRenderState } from "./chat-shell-renderers";
import { deferred } from "./deferred";
import { AgeGate, AgeGateHidden } from "../../age-gate";
import { tNow } from "../../../lib/i18n-context";
import { TabletopDock } from "../../tabletop-dock";

const VoiceStage = deferred(() => import("../../voice-stage").then((m) => m.VoiceStage));
const BattlemapBoard = deferred(() => import("../../battlemap").then((m) => m.BattlemapBoard));

// Most visits open a voice room sooner or later: fetch the stage once the page is idle.
if (typeof window !== "undefined") {
  const idle = window.requestIdleCallback ?? ((run: () => void) => window.setTimeout(run, 2000));
  idle(() => void VoiceStage.preload());
}

/** ChatShell's middle column: the channel header, messages (or a voice stage / the friends page) and the composer. */
export function renderChatMain(v: ShellRenderState) {
  const {
    onlineMembers, canCreateServerInvites, setInviteDialog,
    acceptAttachment, acceptIncomingCall, activeChannel, activeChannelId, activeChannelInfo,
    activeDm, activeScreenShare, activeServer, activeServerId, activeSlashCommand, addMyToken,
    answerInvite, applyTheme, battlemap, battlemapGm, battlemapHidden, beginEdit, blockedUserIds,
    botStreaming, callDuration, canManageChannels, canModerate, canPin, canRecordSessions,
    captions, channelTitle, chooseAttachment, closeBattlemap, composerBlocked, composerRef,
    deleteMessage, diceRoll, dmCall, dmCallView, draft, dragging, editDraft, editingId,
    emojiActive, emojiIndex, emojiMap, emojiMatches, emojiOpen, emojiShortcodeMatch, emojis,
    endDmCall, expandedBlockedMessages, features, fileRef, formatOpen, gamesOpen, gifOpen,
    handleMessageTouchEnd, handleMessageTouchMove, handleMessageTouchStart, handleMessagesScroll,
    handleOpenReactionPicker, handleOpenReactionViewer, handleUnblockUser, hasOlder, hasUnmounted, mountedMessages, showCustomPrompt,
    hiddenServerEmojiIds, hideServerEmoji, hub, inDmHome, incomingDmCall, isDmBlocked, isSelfDm,
    joinServerDirect, jumpToFirstUnread, jumpToLatest, jumpToMessage, leaveGroupDm, livingRoom,
    loadEmojis, loadOlder, loadSaved, longPressTriggeredRef, membersById, membersOpen,
    mentionActive, mentionInbox, mentionMatches, mentionsOpen, mentionsTab, messageEndRef,
    messageFont, messages, messagesScrollRef, mobileActionsMoreId, mobileComposerMenuOpen,
    msnTheme, myPermissions, myTimeoutUntil, noteTyping, notice, nudgeCooling, onChannelDragOver,
    onChannelDrop, onComposerKeyDown, onLocalStroke, onLocalToken, openActionsId, openBattlemap,
    openBotMenu, openDm, openMention, openMentionedChannel, openProfile, openProfileByHandle,
    openThread, openUserMenu, openVoiceChannel, stageFocusRequest, setStageFocusRequest, pendingFiles, pendingInvite, personalEmoticons,
    pickCommand, pickEmojiShortcode, pickMention, pins, pinsOpen, player, pollCounts, pollVoters,
    prefFor, pressBotComponent, quickReactions, quickVoteId, reactionPicker, reactionViewer,
    removeQuickReaction, renameGroupDm, replyMention, replyTarget, resolvedInvites, roleColorFor, roomActivity,
    roomPlayer, runCommand, pressCommandButton, runMusicUiCommand, runSearch, saveEdit, saveVoicePref, savedIds,
    savedList, savedOpen, searchOpen, searchQuery, searchResults, sendMessage, sendNudge,
    sendTextComposer, sendWink, servers, setActiveServerId, setComposerCaret, setDiceRoll,
    setDmCall, setDraft, setDragging, setEditDraft, setEditHistoryId, setEditingId, setEmojiIndex,
    setEmojiOpen, setExpandedBlockedMessages, setFocusedStreamInfo, setFormatOpen,
    setForwardTarget, setGamesOpen, setGifOpen, setGlobalSearchOpen, setGroupDialog, setLightbox,
    setLightboxImage, setMembersOpen, setMentionsOpen, setMentionsTab, setMessageFont,
    setMobileActionsMoreId, setMobileComposerMenuOpen, setMobileNav, setNotice, setOpenActionsId,
    setPdfViewer, setPendingFiles, setPendingFriendCount, setPictureOpen, setPinsOpen,
    setPipDismissed, setPollDialogOpen, setQuickVoteId, setReplyMention, setReplyTarget, setRoomActivity,
    setSavedOpen, setSearchOpen, setSearchQuery, setSearchResults, setSettingsOpen, setSlashIndex,
    setStageChannelId, setStreamVolume, setTtsSpeakingId, setUnreadBarVisible, setVoiceChatOpen,
    setVoiceViewMode, shiftPressed, showCustomConfirm, showJumpLatest, slashActive, slashIndex,
    slashMatches, songSuggest, stageChannel, startDmCall, startGame, streamPreferenceFor, subscribeVoiceChat,
    tagQuery, toggleBattlemap, togglePin, togglePinDm, toggleReaction, toggleSaved,
    toggleStreamMute, touchInput, ttsSpeakingId, typingNames, unreadBarVisible, unreadMarker,
    unreadMentionTotal, unseenCount, user, voice, voiceChannels, voiceChatOpen, voiceParticipants,
    voiceRecorder, voiceRooms, voiceViewMode, wrapSelection,
  } = v;
  // Age-restricted channels show a confirmation instead of the messages and composer.
  const ageRestricted = Boolean(!inDmHome && activeChannel?.nsfw);
  const leaveAgeGate = () => {
    const safe = activeServer?.channels.find((c) => c.kind === "text" && !c.nsfw);
    if (safe) v.setActiveChannelId(safe.id);
    setMobileNav(true);
  };

  const tabletopDockNode =
    !inDmHome && activeServer ? (
      <TabletopDock
        serverId={activeServer.id}
        voiceChannelId={stageChannel?.id || v.voice.channelId || null}
        isDm={v.isServerDm}
        battlemapOpen={Boolean(battlemap) && !battlemapHidden}
        battlemapEncounter={battlemap?.encounter}
        onOpenCharacter={() => {
          if (stageChannel) {
            livingRoom.setOpen(true);
            livingRoom.setVenue("tabletop");
          } else {
            void import("../../../lib/dnd-sso").then((m) =>
              m.openDndCompanion("/sheet", activeServer.id),
            );
          }
        }}
        onToggleBattlemap={() => {
          if (!battlemap) {
            if (battlemapGm) void openBattlemap();
            else setNotice("No map is on the table yet.");
            return;
          }
          toggleBattlemap();
        }}
        onOpenTabletop={() => {
          livingRoom.setOpen(true);
          livingRoom.setVenue("tabletop");
        }}
        onOpenPartyStash={() => v.setPartyStashOpen(true)}
        onRunCommand={(command) => void runCommand(command)}
      />
    ) : null;

  return (
    <section
      className={`chat-panel ${dragging ? "drop-target" : ""}`}
      onDragOver={onChannelDragOver}
      onDragLeave={(event) => {
        // Ignore the flicker as the pointer crosses child elements.
        if (event.currentTarget.contains(event.relatedTarget as Node)) return;
        setDragging(false);
      }}
      onDrop={onChannelDrop}
    >
      {dragging && (
        <div className="drop-overlay" aria-hidden="true">
          <div>{tNow("chat.main.dropToAttach")}</div>
        </div>
      )}
      {!stageChannel && (
        <DiceOverlay
          roll={diceRoll}
          onDone={() => setDiceRoll(null)}
          className="dice-overlay chat-dice-overlay"
        />
      )}
      {inDmHome && !activeChannelId && !stageChannel ? (
        <FriendsView
          onlineUserIds={hub.online}
          voiceRooms={hub.voice}
          servers={v.servers}
          myVoiceChannelId={v.voice.channelId}
          refreshKey={v.friendsTick}
          onJoinVoice={(serverId, channel) => {
            // Open the friend's server and step into their room. A stage seats
            // you in the audience, where you can raise a hand to speak.
            v.setActiveServerId(serverId);
            v.player.prime();
            v.setStageChannelId(channel.id);
            v.setMobileNav(false);
            if (v.voice.channelId !== channel.id) {
              void v.voice.join(channel.id, { startMuted: channel.kind === "stage" });
            }
          }}
          onOpenDm={(targetUser) => {
            void openDm(targetUser.id);
          }}
          onPendingCountChange={(count) => {
            setPendingFriendCount(count);
          }}
          onOpenMobileNav={() => setMobileNav(true)}
          onCreateGroupDm={() => setGroupDialog({ mode: "create" })}
        />
      ) : (
        <>
          <ChatHeader
      setMobileNav={setMobileNav}
      stageChannel={stageChannel}
      inDmHome={inDmHome}
      isSelfDm={isSelfDm}
      activeChannel={activeChannel}
      activeServerName={activeServer?.name || ""}
      channelTitle={channelTitle}
      activeScreenShare={activeScreenShare}
      voiceParticipants={voiceParticipants}
      activeDm={activeDm}
      currentUserId={user?.id}
      voice={voice}
      streamPreferenceFor={streamPreferenceFor}
      toggleStreamMute={toggleStreamMute}
      setStreamVolume={setStreamVolume}
      setStageChannelId={setStageChannelId}
      setPipDismissed={setPipDismissed}
      voiceViewMode={voiceViewMode}
      setVoiceViewMode={setVoiceViewMode}
      battlemap={battlemap}
      openBattlemap={openBattlemap}
      closeBattlemap={closeBattlemap}
      togglePinDm={togglePinDm}
      setGroupDialog={setGroupDialog}
      renameGroupDm={renameGroupDm}
      leaveGroupDm={leaveGroupDm}
      activeChannelId={activeChannelId}
      dmCall={dmCall}
      voiceRooms={voiceRooms}
      setDmCall={setDmCall}
      startDmCall={startDmCall}
      setGlobalSearchOpen={setGlobalSearchOpen}
      searchOpen={searchOpen}
      setSearchOpen={setSearchOpen}
      searchQuery={searchQuery}
      setSearchQuery={setSearchQuery}
      runSearch={runSearch}
      setSearchResults={setSearchResults}
      mentionsOpen={mentionsOpen}
      unreadMentionTotal={unreadMentionTotal}
      setMentionsOpen={setMentionsOpen}
      pinsOpen={pinsOpen}
      setPinsOpen={setPinsOpen}
      savedOpen={savedOpen}
      setSavedOpen={setSavedOpen}
      loadSaved={loadSaved}
      msnTheme={msnTheme}
      setSettingsOpen={setSettingsOpen}
      membersOpen={membersOpen}
      setMembersOpen={setMembersOpen}
      voiceChatOpen={voiceChatOpen}
      setVoiceChatOpen={setVoiceChatOpen}
      onlineFaces={onlineMembers}
      onInvite={canCreateServerInvites ? () => setInviteDialog({ channelId: activeChannelId }) : null}
      tabletopDock={tabletopDockNode}
    />

          {stageChannel ? (
            <div className={`voice-stage-split ${voiceChatOpen && stageChannel.serverId ? "chat-open" : ""}`}>
            <VoiceStage
              channelName={stageChannel.name}
              participants={voiceParticipants}
              connectionId={hub.connectionId}
              serverNow={hub.serverNow}
              voice={voice}
              captions={voice.channelId === stageChannel.id ? captions : undefined}
              livingRoom={voice.channelId === stageChannel.id ? livingRoom : undefined}
              nowPlaying={voice.channelId === stageChannel.id ? roomPlayer : null}
              joined={voice.channelId === stageChannel.id}
              onJoin={() => void openVoiceChannel(stageChannel)}
              onExit={() => setStageChannelId(null)}
              onPopout={() => {
                setStageChannelId(null);
                setPipDismissed(false);
              }}
              hideTopbar={true}
              viewMode={voiceViewMode}
              onViewModeChange={setVoiceViewMode}
              onFocusedChange={setFocusedStreamInfo}
              streamPreferenceFor={streamPreferenceFor}
              onSetStreamVolume={setStreamVolume}
              onToggleStreamMute={toggleStreamMute}
              hubSend={hub.send}
              partyViewers={hub.watching[stageChannel.id]?.viewers}
              focusRequest={stageFocusRequest?.channelId === stageChannel.id ? stageFocusRequest : null}
              onFocusRequestDone={() => setStageFocusRequest(null)}
              tabletopDock={tabletopDockNode}
              serverId={stageChannel.serverId}
              canManageSounds={canManageChannels}
              canProject={canManageChannels}
              // A stage has an audience, so the view splits the room into
              // audible and listening, and offers the listening half a hand.
              stageMode={channelKindInfo(stageChannel.kind).kind === "stage"}
              soundboardEnabled={stageChannel.soundboard !== false}
              // Hosts host: moving seats on and off the stage is a moderation
              // action, and the hub rechecks the same permission.
              canManageStage={hasPermission(myPermissions, Permission.MUTE_MEMBERS)}
              userId={user.id}
              userName={user.displayName}
              activity={roomActivity}
              onActivity={setRoomActivity}
              botActivities={servers.find((server) => server.id === stageChannel.serverId)?.musicBot !== false}
              diceRoll={diceRoll}
              onDiceRollDone={() => setDiceRoll(null)}
              onRollCommand={(command) => void runCommand(command)}
              onOpenParticipantMenu={(event, person) => {
                if (person.bot) {
                  // Only the music bot has a menu; other bot seats have none.
                  if (person.id === "bot:music") openBotMenu(event, "music");
                  return;
                }
                const member = membersById.get(person.id);
                if (member) openUserMenu(event, member);
              }}
              recording={
                <>
                  {features.recordSessions ? (
                    <LiveRecordingDirector
                      channelId={stageChannel.id}
                      recording={hub.recordings[stageChannel.id] || null}
                      participants={voiceParticipants}
                      currentUserId={user.id}
                      canControl={canRecordSessions}
                      speakingStore={voice.speakingStore}
                      onNotice={setNotice}
                    />
                  ) : null}
                  {hub.sessionNotes[stageChannel.id] ? (
                    <SessionNotesBanner
                      channelId={stageChannel.id}
                      notes={hub.sessionNotes[stageChannel.id]}
                      onNotice={setNotice}
                    />
                  ) : null}
                </>
              }
              battlemapOpen={Boolean(battlemap) && !battlemapHidden}
              onToggleBattlemap={() => {
                if (!battlemap) {
                  if (battlemapGm) void openBattlemap();
                  else setNotice("No map is on the table yet.");
                  return;
                }
                toggleBattlemap();
              }}
              battlemap={
                battlemap && !battlemapHidden ? (
                  <BattlemapBoard
                    channelId={stageChannel.id}
                    map={battlemap}
                    gm={battlemapGm}
                    userId={user.id}
                    onClose={closeBattlemap}
                    onAddMyToken={() => {
                      const c = livingRoom.shared.characters[user.id];
                      void addMyToken(c ? { name: c.name, hp: c.hp, maxHp: c.maxHp, portraitUrl: c.portraitUrl } : undefined);
                    }}
                    onLocalToken={onLocalToken}
                    onLocalStroke={onLocalStroke}
                    sharedInitiative={livingRoom.roomId === stageChannel.id ? livingRoom.shared.initiative : undefined}
                    onSetInitiative={livingRoom.roomId === stageChannel.id ? (next) => livingRoom.setShared("initiative", next) : undefined}
                    onRollCommand={(cmd) => void runCommand(cmd)}
                    onOpenTabletop={() => {
                      livingRoom.setOpen(true);
                      livingRoom.setVenue("tabletop");
                    }}
                    onOpenCompanion={() => void import("../../../lib/dnd-sso").then((m) => m.openDndCompanion("/vtt", stageChannel.serverId))}
                    myCharacter={livingRoom.roomId === stageChannel.id ? livingRoom.shared.characters[user.id] ?? null : null}
                    scenes={v.battlemapScenes}
                    lastPing={v.battlemapPing}
                    selectedTokenId={v.selectedBattlemapTokenId}
                    onSelectToken={v.setSelectedBattlemapTokenId}
                    onPrepScene={v.prepBattlemapScene}
                    onSwitchScene={(id) => void v.switchBattlemapScene(id)}
                    onDeleteScene={(id) => void v.deleteBattlemapScene(id)}
                    onSetHpVisibility={(vis) => void v.setBattlemapHpVisibility(vis)}
                    onApplyDamage={v.applyBattlemapDamage}
                  />
                ) : null
              }
            />
            {voiceChatOpen && stageChannel.serverId && (
              <VoiceChatPanel
                channelId={stageChannel.id}
                channelName={stageChannel.name}
                userId={user.id}
                selfHandle={user.username}
                canModerate={canModerate}
                membersById={membersById}
                roleColorFor={roleColorFor}
                emojis={emojiMap}
                subscribe={subscribeVoiceChat}
                onClose={() => setVoiceChatOpen(false)}
                onImage={setLightboxImage}
                onNotice={setNotice}
                onCommand={(raw) => void runCommand(raw)}
              />
            )}
            </div>
          ) : (
            <>
              <SearchPanel
      searchOpen={searchOpen}
      searchQuery={searchQuery}
      channelTitle={channelTitle}
      runSearch={runSearch}
      setSearchOpen={setSearchOpen}
      setSearchQuery={setSearchQuery}
      setSearchResults={setSearchResults}
      searchResults={searchResults}
      jumpToMessage={jumpToMessage}
    />

              <SavedPanel
      savedOpen={savedOpen}
      setSavedOpen={setSavedOpen}
      savedList={savedList}
      setActiveServerId={setActiveServerId}
      jumpToMessage={jumpToMessage}
      toggleSaved={toggleSaved}
    />
              <MentionsPanel
      mentionsOpen={mentionsOpen}
      setMentionsOpen={setMentionsOpen}
      mentionsTab={mentionsTab}
      setMentionsTab={setMentionsTab}
      unreadMentionTotal={unreadMentionTotal}
      mentionInbox={mentionInbox}
      openMention={openMention}
    />

              <PinsPanel
      pinsOpen={pinsOpen}
      channelTitle={channelTitle}
      setPinsOpen={setPinsOpen}
      pins={pins}
      activeChannelId={activeChannelId}
      jumpToMessage={jumpToMessage}
      canPin={canPin}
      togglePin={togglePin}
    />

              <DmCallView
      inDmHome={inDmHome}
      activeChannelId={activeChannelId}
      dmCallView={dmCallView}
      dmCall={dmCall}
      callDuration={callDuration}
      user={user}
      voice={voice}
      setStageChannelId={setStageChannelId}
      endDmCall={endDmCall}
      incomingDmCall={incomingDmCall}
      acceptIncomingCall={acceptIncomingCall}
      activeDm={activeDm}
      setDmCall={setDmCall}
    />

              {/* A forum's posts are its top-level messages, so the board
                  replaces the chat list rather than sitting beside it. The
                  list stays mounted (just hidden) so scroll position and
                  read-marking keep working when you switch back. */}
              {activeChannelInfo.threadContainer && !inDmHome && (
                <ForumBoard
                  posts={messages}
                  channelName={channelTitle}
                  canPost={!composerBlocked}
                  tags={activeChannel?.forumTags}
                  canManageTags={canManageChannels}
                  canModerate={canManageChannels || canPin}
                  currentUserId={v.user.id}
                  draftTags={v.forumDraftTags?.channelId === activeChannelId ? v.forumDraftTags.tags : undefined}
                  onDraftTagsChange={(ids) => {
                    if (activeChannelId) v.setForumDraftTags({ channelId: activeChannelId, tags: ids });
                  }}
                  onSaveTags={async (next) => {
                    if (!activeChannelId) return;
                    const res = await apiFetch<{ servers: typeof v.servers }>(
                      `/api/channels/${encodeURIComponent(activeChannelId)}`,
                      { method: "PATCH", body: JSON.stringify({ forumTags: next }) },
                    );
                    v.setServers(res.servers);
                  }}
                  onSetPostTags={async (postId, ids) => {
                    try {
                      await apiFetch(`/api/messages/${encodeURIComponent(String(postId))}`, {
                        method: "PATCH",
                        body: JSON.stringify({ tags: ids }),
                      });
                    } catch (error) {
                      v.setNotice(error instanceof Error ? error.message : "Could not change the tags.");
                    }
                  }}
                  onOpenPost={(postId) => {
                    // Resolved here rather than passed through, so the board
                    // never has to know about the richer Message type.
                    const post = messages.find((m) => m.id === postId);
                    if (post) void openThread(post);
                  }}
                  onNewPost={() => composerRef.current?.focus()}
                />
              )}

              {pendingInvite && (
                <div className="msn-info-bar" role="status">
                  <span className="msn-info-icon" aria-hidden="true">
                    {GAME_INFO[pendingInvite.game.kind].emoji}
                  </span>
                  <span>
                    <StyledText text={pendingInvite.game.players[0].name} /> has invited you to play{" "}
                    <strong>{GAME_INFO[pendingInvite.game.kind].name}</strong>. Do you want to{" "}
                    <button type="button" onClick={() => void answerInvite("join")}>
                      Accept
                    </button>{" "}
                    (Alt+C) or{" "}
                    <button type="button" onClick={() => void answerInvite("decline")}>
                      Decline
                    </button>{" "}
                    (Alt+D) the invitation?
                  </span>
                </div>
              )}
              <AgeGate
                channelId={activeChannel?.id}
                channelName={activeChannel?.name || ""}
                restricted={ageRestricted}
                onBack={leaveAgeGate}
              >
              <MessageList
      onOpenChannels={() => setMobileNav(true)}
      messagesScrollRef={messagesScrollRef}
      handleMessagesScroll={handleMessagesScroll}
      activeChannelInfo={activeChannelInfo}
      inDmHome={inDmHome}
      unreadBarVisible={unreadBarVisible}
      unreadMarker={unreadMarker}
      activeChannelId={activeChannelId}
      jumpToFirstUnread={jumpToFirstUnread}
      setUnreadBarVisible={setUnreadBarVisible}
      msnTheme={msnTheme}
      hasOlder={hasOlder || hasUnmounted}
      loadOlder={loadOlder}
      isSelfDm={isSelfDm}
      activeDm={activeDm}
      channelTitle={channelTitle}
      activeChannel={activeChannel}
      messages={mountedMessages}
      membersById={membersById}
      openUserMenu={openUserMenu}
      jumpToMessage={jumpToMessage}
      setPinsOpen={setPinsOpen}
      user={user}
      canModerate={canModerate}
      blockedUserIds={blockedUserIds}
      expandedBlockedMessages={expandedBlockedMessages}
      setExpandedBlockedMessages={setExpandedBlockedMessages}
      openActionsId={openActionsId}
      reactionPicker={reactionPicker}
      ttsSpeakingId={ttsSpeakingId}
      setTtsSpeakingId={setTtsSpeakingId}
      handleMessageTouchStart={handleMessageTouchStart}
      handleMessageTouchMove={handleMessageTouchMove}
      handleMessageTouchEnd={handleMessageTouchEnd}
      longPressTriggeredRef={longPressTriggeredRef}
      touchInput={touchInput}
      setOpenActionsId={setOpenActionsId}
      openBotMenu={openBotMenu}
      openProfile={openProfile}
      roleColorFor={roleColorFor}
      activeServer={activeServer}
      setEditHistoryId={setEditHistoryId}
      voice={voice}
      player={player}
      hub={hub}
      openThread={openThread}
      setNotice={setNotice}
      openProfileByHandle={openProfileByHandle}
      setLightboxImage={setLightboxImage}
      emojiMap={emojiMap}
      runCommand={runCommand}
      pressCommandButton={pressCommandButton}
      runMusicUiCommand={runMusicUiCommand}
      startGame={startGame}
      pollCounts={pollCounts}
      pollVoters={pollVoters}
      editingId={editingId}
      editDraft={editDraft}
      setEditDraft={setEditDraft}
      setEditingId={setEditingId}
      saveEdit={saveEdit}
      setPdfViewer={setPdfViewer}
      openMentionedChannel={openMentionedChannel}
      pressBotComponent={pressBotComponent}
      applyTheme={applyTheme}
      resolvedInvites={resolvedInvites}
      servers={servers}
      setActiveServerId={setActiveServerId}
      joinServerDirect={joinServerDirect}
      botStreaming={botStreaming}
      voiceChannels={voiceChannels}
      prefFor={prefFor}
      saveVoicePref={saveVoicePref}
      setLightbox={setLightbox}
      reactionViewer={reactionViewer}
      toggleReaction={toggleReaction}
      handleOpenReactionViewer={handleOpenReactionViewer}
      handleOpenReactionPicker={handleOpenReactionPicker}
      quickVoteId={quickVoteId}
      quickReactions={quickReactions}
      removeQuickReaction={removeQuickReaction}
      emojis={emojis}
      hiddenServerEmojiIds={hiddenServerEmojiIds}
      hideServerEmoji={hideServerEmoji}
      shiftPressed={shiftPressed}
      mobileActionsMoreId={mobileActionsMoreId}
      setReplyTarget={setReplyTarget}
      composerRef={composerRef}
      setMobileActionsMoreId={setMobileActionsMoreId}
      savedIds={savedIds}
      toggleSaved={toggleSaved}
      setForwardTarget={setForwardTarget}
      setQuickVoteId={setQuickVoteId}
      beginEdit={beginEdit}
      canPin={canPin}
      togglePin={togglePin}
      deleteMessage={deleteMessage}
      showCustomConfirm={showCustomConfirm}
      messageEndRef={messageEndRef}
    />
              </AgeGate>

              <div className={`jump-latest-anchor ${activeChannelInfo.threadContainer && !inDmHome ? "forum-list-hidden" : ""}`}>
                <button
                  type="button"
                  className={`jump-latest ${showJumpLatest || unseenCount > 0 ? "visible" : ""} ${unseenCount > 0 ? "has-unseen" : ""}`}
                  onClick={jumpToLatest}
                  aria-label={unseenCount > 0 ? tNow("message.jumpToLatestUnread", { count: unseenCount }) : tNow("message.jumpToLatest")}
                  tabIndex={showJumpLatest || unseenCount > 0 ? 0 : -1}
                  aria-hidden={!(showJumpLatest || unseenCount > 0)}
                >
                  {unseenCount > 0 && (
                    <span className="jump-latest-count">
                      {tNow("message.newCount", { count: unseenCount > 99 ? "99+" : unseenCount })}
                    </span>
                  )}
                  <ChevronDown size={18} strokeWidth={2.4} />
                </button>
              </div>

              {(notice || voice.error) && (
                <button
                  className="notice"
                  onClick={() => {
                    setNotice("");
                    voice.setError("");
                  }}
                  aria-label={tNow("chat.main.dismissNotice")}
                >
                  {notice || voice.error}
                  <span>×</span>
                </button>
              )}

              <AgeGateHidden channelId={activeChannel?.id} restricted={ageRestricted}>
              <NotifyPrompt user={user} />
              {!inDmHome && (
                <SimpleTips
                  liveRoom={
                    activeServer?.channels.find(
                      (channel) => channel.id !== voice.channelId && (voiceRooms[channel.id] ?? []).some((seat) => !seat.bot && !seat.recorder),
                    )?.name ?? null
                  }
                  canInvite={canCreateServerInvites}
                />
              )}
              <Composer
      sendMessage={sendMessage}
      activeSlashCommand={activeSlashCommand}
      draft={draft}
      slashActive={slashActive}
      slashIndex={slashIndex}
      setSlashIndex={setSlashIndex}
      pickCommand={pickCommand}
      slashMatches={slashMatches}
      songSuggest={songSuggest}
      voice={voice}
      mentionActive={mentionActive}
      tagQuery={tagQuery}
      mentionMatches={mentionMatches}
      pickMention={pickMention}
      roleColorFor={roleColorFor}
      emojiActive={emojiActive}
      emojiShortcodeMatch={emojiShortcodeMatch}
      emojiMatches={emojiMatches}
      emojiIndex={emojiIndex}
      setEmojiIndex={setEmojiIndex}
      pickEmojiShortcode={pickEmojiShortcode}
      gifOpen={gifOpen}
      setGifOpen={setGifOpen}
      inDmHome={inDmHome}
      activeServerId={activeServerId}
      canManageChannels={canManageChannels}
      sendText={sendTextComposer}
      setDraft={setDraft}
      composerRef={composerRef}
      loadEmojis={loadEmojis}
      gamesOpen={gamesOpen}
      msnTheme={msnTheme}
      setGamesOpen={setGamesOpen}
      startGame={startGame}
      setStageChannelId={setStageChannelId}
      formatOpen={formatOpen}
      wrapSelection={wrapSelection}
      setFormatOpen={setFormatOpen}
      emojiOpen={emojiOpen}
      setEmojiOpen={setEmojiOpen}
      replyTarget={replyTarget}
      setReplyTarget={setReplyTarget}
      replyMention={replyMention}
      setReplyMention={setReplyMention}
      pendingFiles={pendingFiles}
      setPendingFiles={setPendingFiles}
      showCustomPrompt={showCustomPrompt}
      myTimeoutUntil={myTimeoutUntil}
      isDmBlocked={isDmBlocked}
      activeDm={activeDm}
      handleUnblockUser={handleUnblockUser}
      composerBlocked={composerBlocked}
      isSelfDm={isSelfDm}
      hub={hub}
      messageFont={messageFont}
      setMessageFont={setMessageFont}
      sendWink={sendWink}
      personalEmoticons={personalEmoticons}
      voiceRecorder={voiceRecorder}
      acceptAttachment={acceptAttachment}
      activeChannelId={activeChannelId}
      sendNudge={sendNudge}
      nudgeCooling={nudgeCooling}
      fileRef={fileRef}
      chooseAttachment={chooseAttachment}
      setComposerCaret={setComposerCaret}
      noteTyping={noteTyping}
      onComposerKeyDown={onComposerKeyDown}
      activeChannelInfo={activeChannelInfo}
      channelTitle={channelTitle}
      mobileComposerMenuOpen={mobileComposerMenuOpen}
      setMobileComposerMenuOpen={setMobileComposerMenuOpen}
      setPollDialogOpen={setPollDialogOpen}
      typingNames={typingNames}
      messages={messages}
      user={user}
      myCharacterName={!inDmHome ? livingRoom.shared.characters[user.id]?.name ?? null : null}
      icActive={Boolean(activeChannelId && v.icModeByChannel[activeChannelId])}
      onToggleIc={
        activeChannelId && !inDmHome
          ? () =>
              v.setIcModeByChannel((prev) => ({
                ...prev,
                [activeChannelId]: !prev[activeChannelId],
              }))
          : undefined
      }
    />
              </AgeGateHidden>
            </>
          )}
          {msnTheme && (
            <MsnDisplayPictures
              them={
                inDmHome && activeDm
                  ? { ...activeDm.user, name: activeDm.user.displayName }
                  : {
                      name: activeServer?.name || "Hoffle",
                      avatar: activeServer?.icon || "H",
                      avatarUrl: activeServer?.iconUrl,
                      color: "#3a6ea5",
                    }
              }
              me={user ? { ...user, name: user.displayName } : null}
              onChangeMine={() => setPictureOpen(true)}
            />
          )}
        </>
      )}
    </section>
  );
}
