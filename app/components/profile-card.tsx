"use client";

import { useModuleOn } from "@/app/lib/modules";
import { useEffect, useRef } from "react";
import type { PublicRole } from "@/lib/servers";
import { bannerBackground, type Member } from "@/lib/users";
import { Avatar } from "./avatar";
import { PrideBadges } from "./pride-badges";
import { scopeProfileCss } from "@/lib/themes";
import { StyledText } from "./message-body";
import { AvatarDecoration, ProfileEffect, ProfileFrameArt } from "./cosmetics-lite";
import { cardLook, useCardPointer } from "../lib/profile-look";
import { useI18n } from "../lib/i18n-context";
import { CardBackdrop, CardChrome, StyledName } from "./profile-style-parts";

interface ProfileCardProps {
  member: Member;
  online: boolean;
  /** Roles the member holds on the active server, highest first. */
  roles: PublicRole[];
  isSelf: boolean;
  onMessage: () => void;
  onClose: () => void;
}

function memberSince(iso: string | undefined, locale: string): string {
  if (!iso) return "";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleDateString(locale, {
    year: "numeric",
    month: "long",
    day: "numeric",
  });
}

/** A Discord-style profile: avatar, name, status, roles, and a message button. */
export function ProfileCard({
  member,
  online,
  roles,
  isSelf,
  onMessage,
  onClose,
}: ProfileCardProps) {
  const { t, locale } = useI18n();
  const cosmeticsOn = useModuleOn("cosmetics");
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const nameColor = roles[0]?.color;
  const since = memberSince(member.createdAt, locale);
  const safeScopeId = member.id.replace(/[^a-zA-Z0-9_-]/g, "_");
  const hostRef = useRef<HTMLDivElement>(null);
  const look = cardLook(member.profileStyle, member.color);
  useCardPointer(hostRef, member.profileStyle?.motion || (look.themed ? "tilt" : "still"));

  return (
    <div
      className="modal-backdrop"
      role="dialog"
      aria-modal="true"
      onClick={onClose}
    >
      <div ref={hostRef} className={`pframe-host ${look.host}`} style={look.style}>
      <div
        className={`profile-card user-profile-scoped-${safeScopeId}${cosmeticsOn && member.profileFrame && member.profileFrame !== "none" ? ` profile-frame-${member.profileFrame}` : ""}${look.card ? ` ${look.card}` : ""}`}
        data-user-profile={member.id}
        data-has-custom-css={Boolean(member.customCss && member.customCss.trim())}
        onClick={(event) => event.stopPropagation()}
      >
        {member.customCss && (
          <style
            dangerouslySetInnerHTML={{
              __html: scopeProfileCss(member.customCss, member.id),
            }}
          />
        )}
        <CardBackdrop themed={look.themed} />
        <ProfileEffect id={member.profileEffect} />
        <div
          className="profile-banner"
          style={{
            background: bannerBackground(member.bannerUrl, nameColor || "") || undefined,
          }}
        />
        <button
          type="button"
          className="profile-close"
          onClick={onClose}
          aria-label={t("chat.profileCard.closeAria")}
        >
          ×
        </button>

        <div className={`profile-card-avatar-wrap avatar-frame-${(cosmeticsOn && member.avatarFrame) || "none"}`}>
          <Avatar
            className="profile-avatar"
            avatar={member.avatar}
            avatarUrl={member.avatarUrl}
            color={member.color}
          />
          <AvatarDecoration id={member.avatarFrame} />
        </div>

        <div className="profile-body">
          <div className="profile-name">
            <strong style={{ color: nameColor || undefined }}>
              <StyledName name={member.displayName} style={member.profileStyle} live />
            </strong>
            {member.isAdmin && <span className="profile-badge owner">{t("chat.profileCard.owner")}</span>}
            <PrideBadges badges={member.prideBadges} compact />
            <span className={`profile-status ${online ? "online" : ""}`}>
              {online ? t("chat.profileCard.online") : t("chat.profileCard.offline")}
            </span>
          </div>
          <div className="profile-handle">@{member.username}{member.home ? `@${member.home}` : ""}</div>
          {member.tagline && (
            <div className="profile-tagline" title={member.tagline}>
              {member.tagline}
            </div>
          )}
          {member.customStatus && (
            <div className="profile-custom-status"><StyledText text={member.customStatus} /></div>
          )}

          {roles.length > 0 && (
            <div className="profile-section">
              <span className="profile-label">{t("chat.profileCard.roles")}</span>
              <div className="profile-roles">
                {roles.map((role) => (
                  <span
                    key={role.id}
                    className="profile-role"
                    style={{
                      borderColor: role.color,
                      color: role.color,
                    }}
                  >
                    <span
                      className="profile-role-dot"
                      style={{ background: role.color }}
                    />
                    {role.name}
                  </span>
                ))}
              </div>
            </div>
          )}

          {since && (
            <div className="profile-section">
              <span className="profile-label">{t("chat.profileCard.memberSince")}</span>
              <div>{since}</div>
            </div>
          )}

          <button type="button" className="profile-message" onClick={onMessage}>
            {isSelf ? t("chat.profileCard.noteToSelf") : t("chat.profileCard.message")}
          </button>
        </div>
      </div>
      <ProfileFrameArt id={member.profileFrame} />
      <CardChrome themed={look.themed} />
      </div>
    </div>
  );
}
