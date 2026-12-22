import { ChatRecord, MirageSettings } from '../types/mirage';

export function normalizeNotificationMode(
  raw?: string | null
): 'default' | 'whitelist' | 'mute_all' {
  const s = String(raw || '').trim().toLowerCase();
  if (s === 'whitelist') return 'whitelist';
  if (s === 'mute_all' || s === 'mute-all' || s === 'muteall') return 'mute_all';
  return 'default';
}

/**
 * Evaluates whether an incoming message should trigger a popup/sound.
 * Mirrors tg_core::settings::AdvancedConfig::should_notify_message 1:1.
 */
export function shouldNotifyIncomingMessage(
  adv: MirageSettings['advanced'] | undefined,
  chatId: number,
  chat: ChatRecord | undefined,
  selfUserId: number | null | undefined,
  isOutgoing: boolean,
  senderId?: number | null
): boolean {
  if (adv?.notifications_enabled === false || isOutgoing) {
    return false;
  }
  if (selfUserId && selfUserId !== 0 && (chatId === selfUserId || senderId === selfUserId)) {
    return false;
  }
  const mode = normalizeNotificationMode(adv?.notification_mode);
  if (mode === 'mute_all') {
    return false;
  }
  const whitelist = adv?.notification_whitelist_ids ?? [];
  if (mode === 'whitelist') {
    return whitelist.includes(chatId);
  }
  const mutedIds = adv?.notification_muted_ids ?? [];
  if (mutedIds.includes(chatId)) {
    return false;
  }
  if (whitelist.includes(chatId)) {
    return true;
  }
  if (chat) {
    return !chat.is_muted;
  }
  if (chatId > 0) {
    return !adv?.mute_new_private_chats;
  }
  if (chatId <= -1000000000000) {
    return !adv?.mute_new_groups && !adv?.mute_new_channels;
  }
  return !adv?.mute_new_groups;
}
