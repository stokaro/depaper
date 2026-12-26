import type { ReactNode } from 'react';

/** Small signs, drawn for Depaper on a grid of 16. The control around them has the name. */
function Icon({ children, mirrored }: { children: ReactNode; mirrored?: boolean }) {
  return (
    <svg
      width="16"
      height="16"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.75"
      strokeLinecap="square"
      aria-hidden="true"
      data-mirrored={mirrored || undefined}
    >
      {children}
    </svg>
  );
}

export const DownIcon = () => (
  <Icon>
    <path d="M4 6l4 4 4-4" />
  </Icon>
);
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
export const CrossIcon = () => (
  <Icon>
    <path d="M4.5 4.5l7 7M11.5 4.5l-7 7" />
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
export const MenuIcon = () => (
  <Icon>
    <path d="M2.5 4h11M2.5 8h11M2.5 12h11" />
  </Icon>
);
export const BellIcon = () => (
  <Icon>
    <path d="M3 11.5h10l-1.25-2V7a3.75 3.75 0 0 0-7.5 0v2.5zM6.75 13.75h2.5" />
  </Icon>
);
export const UploadIcon = () => (
  <Icon>
    <path d="M8 10.5V2.75M4.75 5.75L8 2.5l3.25 3.25M2.5 10.5v3h11v-3" />
  </Icon>
);
export const PersonIcon = () => (
  <Icon>
    <path d="M8 8a2.75 2.75 0 1 0 0-5.5A2.75 2.75 0 0 0 8 8zM2.75 13.5c.5-2.25 2.5-3.25 5.25-3.25s4.75 1 5.25 3.25" />
  </Icon>
);
export const PeopleIcon = () => (
  <Icon>
    <path d="M6 7.75a2.25 2.25 0 1 0 0-4.5 2.25 2.25 0 0 0 0 4.5zM1.75 13c.35-2 1.85-3 4.25-3s3.9 1 4.25 3M10.5 3.5a2.1 2.1 0 0 1 0 4M12.25 10.25c1.15.45 1.8 1.35 2 2.75" />
  </Icon>
);
export const CheckIcon = () => (
  <Icon>
    <path d="M3 8.5l3.25 3.25L13 4.75" />
  </Icon>
);
export const AlarmIcon = () => (
  <Icon>
    <path d="M8 2.25L14.5 13.5h-13zM8 6.5v3.25M8 11.5v.25" />
  </Icon>
);
export const InfoIcon = () => (
  <Icon>
    <path d="M8 14A6 6 0 1 0 8 2a6 6 0 0 0 0 12zM8 7.5V11M8 5v.25" />
  </Icon>
);
export const CopyIcon = () => (
  <Icon>
    <path d="M5.5 5.5h8v8h-8zM10.5 5.5v-3h-8v8h3" />
  </Icon>
);
export const DashboardIcon = () => (
  <Icon>
    <path d="M2.5 2.5h4.5v6H2.5zM9.5 2.5h4v3h-4zM9.5 8h4v5.5h-4zM2.5 11h4.5v2.5H2.5z" />
  </Icon>
);
export const DocumentsIcon = () => (
  <Icon>
    <path d="M5 2.5h8.5v9H5zM5 4.5H2.5v9H11v-2M7.5 5.5H11M7.5 8.25H11" />
  </Icon>
);
export const TagIcon = () => (
  <Icon>
    <path d="M2.5 2.5h5.75l5.25 5.25-5.75 5.75L2.5 8.25zM5.5 5.5v.1" />
  </Icon>
);
export const ViewIcon = () => (
  <Icon>
    <path d="M2.5 3.5h11M2.5 8h7M2.5 12.5h4M10.75 11l1.5 1.5 2.5-3" />
  </Icon>
);
export const LinkIcon = () => (
  <Icon>
    <path d="M6.75 9.25l2.5-2.5M7.5 4.75l1.75-1.75a2.65 2.65 0 0 1 3.75 3.75L11.25 8.5M8.5 11.25L6.75 13A2.65 2.65 0 0 1 3 9.25L4.75 7.5" />
  </Icon>
);
export const WorkflowIcon = () => (
  <Icon>
    <path d="M2.5 2.5h4v4h-4zM9.5 9.5h4v4h-4zM4.5 6.5V11.5h5" />
  </Icon>
);
export const ZoneIcon = () => (
  <Icon>
    <path d="M2.5 5.5v-3h3M10.5 2.5h3v3M13.5 10.5v3h-3M5.5 13.5h-3v-3M5.5 6.5h5M5.5 9.5h3" />
  </Icon>
);
export const MailIcon = () => (
  <Icon>
    <path d="M2 3.5h12v9H2zM2.25 4l5.75 4.75L13.75 4" />
  </Icon>
);
/** An arrow that turns back, for a thing that returns to its old place. */
export const RestoreIcon = () => (
  <Icon mirrored>
    <path d="M3 3.5v3.75h3.75M3.25 7A5 5 0 1 1 4 11.25" />
  </Icon>
);
export const EditIcon = () => (
  <Icon>
    <path d="M3 13l.6-2.8L10.7 3l2.3 2.3-7.2 7.1zM9 4.7l2.3 2.3" />
  </Icon>
);
/** More actions are behind this control. */
export const MoreIcon = () => (
  <Icon>
    <path d="M8 3.5v0M8 8v0M8 12.5v0" strokeWidth="2.5" />
  </Icon>
);
export const TrashIcon = () => (
  <Icon>
    <path d="M2.5 4.5h11M6 4.25V2.5h4v1.75M4 4.5l.6 9h6.8l.6-9M6.75 7v4M9.25 7v4" />
  </Icon>
);
export const SettingsIcon = () => (
  <Icon>
    <path d="M2.5 4.5h5M11.5 4.5h2M2.5 11.5h2M8.5 11.5h5M9.5 2.75v3.5M6.5 9.75v3.5" />
  </Icon>
);
export const ServerIcon = () => (
  <Icon>
    <path d="M2.5 2.5h11v4.5h-11zM2.5 9h11v4.5h-11zM5 4.75v.1M5 11.25v.1" />
  </Icon>
);
export const TasksIcon = () => (
  <Icon>
    <path d="M2.25 4l1.25 1.25 2-2.25M8 4.25h5.5M2.25 11l1.25 1.25 2-2.25M8 11.25h5.5" />
  </Icon>
);
export const LogIcon = () => (
  <Icon>
    <path d="M3 2.5h10v11H3zM5.5 5.5h5M5.5 8h5M5.5 10.5h2.5" />
  </Icon>
);
export const BookIcon = () => (
  <Icon>
    <path d="M8 4.25C6.5 3 4.5 2.75 2.25 2.75v9.5c2.25 0 4.25.25 5.75 1.5 1.5-1.25 3.5-1.5 5.75-1.5v-9.5C11.5 2.75 9.5 3 8 4.25zM8 4.25v9.5" />
  </Icon>
);
export const KeyboardIcon = () => (
  <Icon>
    <path d="M1.75 4h12.5v8H1.75zM4.5 6.5v.1M7 6.5v.1M9.5 6.5v.1M12 6.5v.1M5 9.5h6" />
  </Icon>
);
/** A globe. */
export const LanguageIcon = () => (
  <Icon>
    <path d="M14 8A6 6 0 1 1 2 8a6 6 0 0 1 12 0M2.2 8h11.6M8 2c2 1.8 2.7 3.8 2.7 6S10 12.200 8 14C6 12.200 5.300 10.200 5.300 8S6 3.800 8 2" />
  </Icon>
);
export const SignOutIcon = () => (
  <Icon mirrored>
    <path d="M6.5 2.5h-4v11h4M6 8h7.5M10.5 5l3 3-3 3" />
  </Icon>
);
/** A page whose navigation gets narrow or wide. */
export const NarrowIcon = () => (
  <Icon mirrored>
    <path d="M2.5 2.5h11v11h-11zM6 2.5v11" />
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
export const SearchIcon = () => (
  <Icon>
    <path d="M7 11.5a4.5 4.5 0 1 0 0-9 4.5 4.5 0 0 0 0 9zM10.5 10.5l3 3" />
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
