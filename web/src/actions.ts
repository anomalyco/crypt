import type { UiKind } from "./skins/types"
import type {
  AccentId,
  AppearanceMode,
  ConvKey,
  DensityId,
  DraftMode,
  DraftRowData,
  MessageAttachment,
  PaletteMode,
  TextSizeId,
  ThemeId,
  ThreadRow,
} from "./types"

export interface Actions {
  // Auth
  login: (secret: string) => Promise<void>
  logout: () => Promise<void>
  // Navigation
  openScope: (scope: string, tab?: string | null) => void
  selectTab: (tabId: string) => void
  toggleFolders: () => void
  closeFolders: () => void
  openSettings: () => void
  closeSettings: () => void
  openPalette: (mode?: PaletteMode) => void
  closePalette: () => void
  setPaletteQuery: (q: string) => void
  setPaletteIndex: (i: number) => void
  // List & Search
  setCursor: (key: string | null) => void
  openThread: (thread: ThreadRow) => void
  openDraftRow: (row: DraftRowData) => void
  loadMore: () => void
  runSearch: (query: string) => void
  exitSearch: () => void
  checkNow: (account?: string) => void
  // Mail mutations
  archiveKey: (key: ConvKey, leaveReader?: boolean) => void
  spamKey: (key: ConvKey, on: boolean, leaveReader?: boolean) => void
  trashKey: (key: ConvKey, leaveReader?: boolean) => void
  toggleStar: (key: ConvKey, currentlyStarred: boolean) => void
  toggleRead: (key: ConvKey, currentlyUnread: boolean) => void
  undoLast: () => void
  // Reader
  backFromReader: () => void
  toggleMessage: (msgId: string) => void
  toggleQuoted: (msgId: string) => void
  toggleImages: (msgId: string) => void
  unsubscribeMessage: (key: ConvKey, messageId: string) => void
  loadEarlierMessages: () => void
  copyOtp: (code: string) => void
  downloadAttachment: (key: ConvKey, messageId: string, att: MessageAttachment) => void
  // Compose
  startDraft: (mode: DraftMode, account?: string, parentMsgId?: string) => void
  updateComposeField: (field: "toText" | "ccText" | "bccText" | "subject" | "body", value: string) => void
  toggleComposeBcc: () => void
  saveCompose: (quiet?: boolean) => Promise<boolean>
  sendCompose: () => Promise<void>
  discardCompose: () => Promise<void>
  closeCompose: () => void
  pickDraftFrom: (address: string) => void
  // Identities & aliases
  setDefaultFrom: (account: string, address: string | null) => Promise<void>
  addSenderAlias: (account: string, pattern: string) => Promise<void>
  removeSenderAlias: (account: string, pattern: string) => Promise<void>
  openAliases: (account?: string) => void
  // Preferences
  setMode: (mode: AppearanceMode) => void
  setTheme: (theme: ThemeId) => void
  setAccent: (accent: AccentId) => void
  setDensity: (density: DensityId) => void
  setShowAccountLabels: (on: boolean) => void
  setTextSize: (size: TextSizeId) => void
  setLayout: (layout: UiKind) => void
  resetPrefs: () => void
}
