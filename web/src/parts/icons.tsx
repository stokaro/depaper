import { Icon } from './start-icons.tsx';

/** The signs that the start of the interface needs too. A file of the start takes them from there. */
export {
  AlarmIcon,
  BellIcon,
  BookIcon,
  CheckIcon,
  CrossIcon,
  DashboardIcon,
  DocumentsIcon,
  DownIcon,
  EditIcon,
  InfoIcon,
  KeyboardIcon,
  LanguageIcon,
  LinkIcon,
  LogIcon,
  MailIcon,
  MenuIcon,
  NarrowIcon,
  PeopleIcon,
  PersonIcon,
  SearchIcon,
  ServerIcon,
  SettingsIcon,
  SignOutIcon,
  TagIcon,
  TasksIcon,
  TrashIcon,
  UploadIcon,
  ViewIcon,
  WorkflowIcon,
  ZoneIcon,
} from './start-icons.tsx';

export const UpIcon = () => (
  <Icon>
    <path d="M4 10l4-4 4 4" />
  </Icon>
);
/** Points against the reading direction. */
export const BackIcon = () => (
  <Icon mirrored>
    <path d="M10 4L6 8l4 4" />
  </Icon>
);
/** Points in the reading direction. */
export const ForwardIcon = () => (
  <Icon mirrored>
    <path d="M6 4l4 4-4 4" />
  </Icon>
);
export const PlusIcon = () => (
  <Icon>
    <path d="M8 3.5v9M3.5 8h9" />
  </Icon>
);
export const MinusIcon = () => (
  <Icon>
    <path d="M3.5 8h9" />
  </Icon>
);
export const SelectIcon = () => (
  <Icon>
    <path d="M2.5 2.5h11v11h-11zM5 8.2l2.2 2.2L11 6" />
  </Icon>
);
export const CalendarIcon = () => (
  <Icon>
    <path d="M2.5 4h11v9.5h-11zM2.5 7h11M5.5 2.5V4M10.5 2.5V4" />
  </Icon>
);
export const CopyIcon = () => (
  <Icon>
    <path d="M5.5 5.5h8v8h-8zM10.5 5.5v-3h-8v8h3" />
  </Icon>
);
/** An arrow that turns back, for a thing that returns to its old place. */
export const RestoreIcon = () => (
  <Icon mirrored>
    <path d="M3 3.5v3.75h3.75M3.25 7A5 5 0 1 1 4 11.25" />
  </Icon>
);
/** More actions are behind this control. */
export const MoreIcon = () => (
  <Icon>
    <path d="M8 3.5v0M8 8v0M8 12.5v0" strokeWidth="2.5" />
  </Icon>
);
/** The three forms of the document list. */
export const TableIcon = () => (
  <Icon>
    <path d="M2.5 3.5h11M2.5 6.5h11M2.5 9.5h11M2.5 12.5h11" />
  </Icon>
);
export const SmallCardsIcon = () => (
  <Icon>
    <path d="M2.5 2.5h4v4.5h-4zM9.5 2.5h4v4.5h-4zM2.5 9.5h4v4h-4zM9.5 9.5h4v4h-4z" />
  </Icon>
);
export const LargeCardsIcon = () => (
  <Icon>
    <path d="M2.5 2.5h4v4.5h-4zM2.5 9.5h4v4h-4zM9 3.25h4.5M9 6h3M9 10.25h4.5M9 13h3" />
  </Icon>
);
export const FieldsIcon = () => (
  <Icon>
    <path d="M2.5 2.5h11v11h-11zM6.25 2.5v11M9.75 2.5v11" />
  </Icon>
);
export const SortIcon = () => (
  <Icon>
    <path d="M4.5 2.75v10M2.25 10.5l2.25 2.5 2.25-2.5M11.5 13.25v-10M9.25 5.5l2.25-2.5 2.25 2.5" />
  </Icon>
);
export const OpenIcon = () => (
  <Icon mirrored>
    <path d="M6.5 3.5h-4v10h10v-4M9.5 2.5h4v4M13 3L7.5 8.5" />
  </Icon>
);
export const DownloadIcon = () => (
  <Icon>
    <path d="M8 2.5v7.5M4.75 7L8 10.25 11.25 7M2.5 13.5h11" />
  </Icon>
);
export const NoteIcon = () => (
  <Icon>
    <path d="M2.5 2.5h11v8h-6l-3 3v-3h-2z" />
  </Icon>
);
export const FileIcon = () => (
  <Icon>
    <path d="M3.5 1.75h6l3 3v9.5h-9zM9.25 2v3h3" />
  </Icon>
);
export const PrivateIcon = () => (
  <Icon>
    <path d="M3.5 7.5h9v6h-9zM5.5 7.25V5a2.5 2.5 0 0 1 5 0v2.25" />
  </Icon>
);
/** The sign before a number. */
export const NumberIcon = () => (
  <Icon>
    <path d="M6.5 2.5l-1.5 11M11 2.5l-1.5 11M3 6h10.5M2.5 10H13" />
  </Icon>
);
export const FolderIcon = () => (
  <Icon>
    <path d="M2 3.5h4.5L8 5.25h6v7.25H2z" />
  </Icon>
);
export const FilterIcon = () => (
  <Icon>
    <path d="M2.25 3h11.5L9.5 8.25V13L6.5 11.5V8.25z" />
  </Icon>
);
/** An eye: look at the file without opening the document. */
export const PreviewIcon = () => (
  <Icon>
    <path d="M1.5 8C3 5 5.25 3.5 8 3.5S13 5 14.5 8C13 11 10.75 12.5 8 12.5S3 11 1.5 8zM8 9.75a1.75 1.75 0 1 0 0-3.5 1.75 1.75 0 0 0 0 3.5z" />
  </Icon>
);
export const PrintIcon = () => (
  <Icon>
    <path d="M4.5 6V2.5h7V6M4.5 11.5h-2.25V6h11.5v5.5H11.5M4.5 9.25h7v4.25h-7z" />
  </Icon>
);
export const LockIcon = () => (
  <Icon>
    <path d="M3.5 7.25h9v6.25h-9zM5.25 7V5a2.75 2.75 0 0 1 5.5 0v2M8 9.75v1.5" />
  </Icon>
);
/** A die. */
export const RandomIcon = () => (
  <Icon>
    <path d="M2.5 2.5h11v11h-11zM5.75 5.75h0M10.25 5.75h0M8 8h0M5.75 10.25h0M10.25 10.25h0" />
  </Icon>
);
/** An arrow that turns against the clock. Not mirrored, because left stays left. */
export const TurnLeftIcon = () => (
  <Icon>
    <path d="M2.75 3v3.5h3.5M3 6.25a5.25 5.25 0 1 1-.25 3" />
  </Icon>
);
export const TurnRightIcon = () => (
  <Icon>
    <path d="M13.25 3v3.5h-3.5M13 6.25a5.25 5.25 0 1 0 .25 3" />
  </Icon>
);
/** A row can be dragged here. */
export const GripIcon = () => (
  <Icon>
    <path d="M6 4h0M10 4h0M6 8h0M10 8h0M6 12h0M10 12h0" />
  </Icon>
);
