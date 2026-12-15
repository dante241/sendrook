import type { Component } from 'svelte';
import type { LucideProps } from '@lucide/svelte';
import Search from '@lucide/svelte/icons/search';
import Code from '@lucide/svelte/icons/code';
import CodeXml from '@lucide/svelte/icons/code-xml';
import Sparkles from '@lucide/svelte/icons/sparkles';
import PanelRight from '@lucide/svelte/icons/panel-right';
import PanelLeft from '@lucide/svelte/icons/panel-left';
import Copy from '@lucide/svelte/icons/copy';
import ArrowDownToLine from '@lucide/svelte/icons/arrow-down-to-line';
import Bookmark from '@lucide/svelte/icons/bookmark';
import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
import Share from '@lucide/svelte/icons/share';
import Folder from '@lucide/svelte/icons/folder';
import GitBranch from '@lucide/svelte/icons/git-branch';
import Pin from '@lucide/svelte/icons/pin';
import ShieldCheck from '@lucide/svelte/icons/shield-check';
import Play from '@lucide/svelte/icons/play';
import TriangleAlert from '@lucide/svelte/icons/triangle-exclamation-point';
import X from '@lucide/svelte/icons/x';
import ChevronDown from '@lucide/svelte/icons/chevron-down';
import ChevronUp from '@lucide/svelte/icons/chevron-up';
import ChevronRight from '@lucide/svelte/icons/chevron-right';
import ChevronsUpDown from '@lucide/svelte/icons/chevrons-up-down';
import Plus from '@lucide/svelte/icons/plus';
import Minus from '@lucide/svelte/icons/minus';
import Pencil from '@lucide/svelte/icons/pencil';
import Eye from '@lucide/svelte/icons/eye';
import EyeOff from '@lucide/svelte/icons/eye-off';
import GripVertical from '@lucide/svelte/icons/grip-vertical';
import Trash2 from '@lucide/svelte/icons/trash';
import ExternalLink from '@lucide/svelte/icons/external-link';
import WrapText from '@lucide/svelte/icons/text-wrap';
import Settings from '@lucide/svelte/icons/settings';
import Lock from '@lucide/svelte/icons/lock';
import Cookie from '@lucide/svelte/icons/cookie';
import Terminal from '@lucide/svelte/icons/terminal';
import Layers from '@lucide/svelte/icons/layers';
import PanelBottom from '@lucide/svelte/icons/panel-bottom';
import CircleAlert from '@lucide/svelte/icons/circle-exclamation-point';
import Undo2 from '@lucide/svelte/icons/undo-2';
import FolderOpen from '@lucide/svelte/icons/folder-open';
import Globe from '@lucide/svelte/icons/globe';
import Send from '@lucide/svelte/icons/send';
import Check from '@lucide/svelte/icons/check';
import FileCheck from '@lucide/svelte/icons/file-check';
import FilePlus from '@lucide/svelte/icons/file-plus';
import FileText from '@lucide/svelte/icons/file-text';
import ChartLine from '@lucide/svelte/icons/chart-line';
import Activity from '@lucide/svelte/icons/activity';
import PanelsTopLeft from '@lucide/svelte/icons/panels-top-left';
import Puzzle from '@lucide/svelte/icons/puzzle';

/** Every icon the app draws. Names follow the design hand-off; a few point at the file Lucide renamed them to. */
export const ICON_NAMES = [
  'search',
  'code',
  'code-xml',
  'sparkles',
  'panel-right',
  'panel-left',
  'copy',
  'arrow-down-to-line',
  'bookmark',
  'arrow-left-right',
  'share',
  'folder',
  'git-branch',
  'pin',
  'shield-check',
  'play',
  'triangle-alert',
  'x',
  'chevron-down',
  'chevron-up',
  'chevron-right',
  'chevrons-up-down',
  'plus',
  'minus',
  'pencil',
  'eye',
  'eye-off',
  'grip-vertical',
  'trash-2',
  'external-link',
  'wrap-text',
  'settings',
  'lock',
  'cookie',
  'terminal',
  'layers',
  'panel-bottom',
  'circle-alert',
  'undo-2',
  'folder-open',
  'globe',
  'send',
  'check',
  'file-check',
  'file-plus',
  'file-text',
  'chart-line',
  'activity',
  'panels-top-left',
  'puzzle',
] as const;

export type IconName = (typeof ICON_NAMES)[number];

export const ICONS: Record<IconName, Component<LucideProps>> = {
  search: Search,
  code: Code,
  'code-xml': CodeXml,
  sparkles: Sparkles,
  'panel-right': PanelRight,
  'panel-left': PanelLeft,
  copy: Copy,
  'arrow-down-to-line': ArrowDownToLine,
  bookmark: Bookmark,
  'arrow-left-right': ArrowLeftRight,
  share: Share,
  folder: Folder,
  'git-branch': GitBranch,
  pin: Pin,
  'shield-check': ShieldCheck,
  play: Play,
  'triangle-alert': TriangleAlert,
  x: X,
  'chevron-down': ChevronDown,
  'chevron-up': ChevronUp,
  'chevron-right': ChevronRight,
  'chevrons-up-down': ChevronsUpDown,
  plus: Plus,
  minus: Minus,
  pencil: Pencil,
  eye: Eye,
  'eye-off': EyeOff,
  'grip-vertical': GripVertical,
  'trash-2': Trash2,
  'external-link': ExternalLink,
  'wrap-text': WrapText,
  settings: Settings,
  lock: Lock,
  cookie: Cookie,
  terminal: Terminal,
  layers: Layers,
  'panel-bottom': PanelBottom,
  'circle-alert': CircleAlert,
  'undo-2': Undo2,
  'folder-open': FolderOpen,
  globe: Globe,
  send: Send,
  check: Check,
  'file-check': FileCheck,
  'file-plus': FilePlus,
  'file-text': FileText,
  'chart-line': ChartLine,
  activity: Activity,
  'panels-top-left': PanelsTopLeft,
  puzzle: Puzzle,
};
