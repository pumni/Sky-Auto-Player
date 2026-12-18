import { ListMusic, ListPlus, MoreHorizontal, Pencil, Trash2 } from 'lucide-react';
import type { LibraryPlaylistSummary } from '../../bridge/DesktopBridge';
import { Button } from '../ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '../ui/dropdown-menu';
import { WorkbenchRailButton } from '../workbench/WorkbenchRailButton';

interface PlaylistNavItemProps {
  playlist: LibraryPlaylistSummary;
  active: boolean;
  pending: boolean;
  onSelect: () => void;
  onAddSongs: () => void;
  onRename: () => void;
  onDelete: () => void;
}

export function PlaylistNavItem({
  playlist,
  active,
  pending,
  onSelect,
  onAddSongs,
  onRename,
  onDelete,
}: PlaylistNavItemProps) {
  return (
    <div
      data-slot="playlist-nav-item"
      className="group relative h-[var(--rail-item-size)] min-h-[var(--rail-item-size)] min-w-0 rounded-control"
      data-playlist-active={active}
    >
      <WorkbenchRailButton
        density="navigation"
        layout="navigation"
        selected={active}
        className="pr-8"
        data-slot="library-nav-item"
        type="button"
        aria-current={active ? 'page' : undefined}
        onClick={onSelect}
      >
        <span
          data-slot="library-nav-icon"
          className="grid size-[38px] place-items-center"
          aria-hidden="true"
        >
          <ListMusic className="size-[var(--rail-icon-size)]" strokeWidth={1.6} />
        </span>
        <span
          data-slot="library-nav-label"
          className="min-w-0 overflow-hidden text-ellipsis whitespace-nowrap pl-1 pr-1"
        >
          {playlist.name}
        </span>
      </WorkbenchRailButton>
      <DropdownMenu>
        <DropdownMenuTrigger
          render={
            <Button
              variant="ghost"
              size="icon-sm"
              className="absolute top-1/2 right-0 z-10 size-[30px] -translate-y-1/2 border-0 bg-transparent p-0 text-text-tertiary opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 group-data-[playlist-active=true]:opacity-100 aria-expanded:opacity-100 hover:bg-control-hover hover:text-foreground active:bg-transparent focus-visible:opacity-100"
              type="button"
              aria-label={`More actions for ${playlist.name}`}
              disabled={pending}
            />
          }
        >
          <MoreHorizontal className="size-4" aria-hidden="true" />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" aria-label={`${playlist.name} actions`}>
          <DropdownMenuItem className="h-8 gap-2 text-[13px]" onClick={onAddSongs}>
            <ListPlus className="size-[15px]" aria-hidden="true" />
            <span>Add songs</span>
          </DropdownMenuItem>
          <DropdownMenuItem className="h-8 gap-2 text-[13px]" onClick={onRename}>
            <Pencil className="size-[15px]" aria-hidden="true" />
            <span>Rename</span>
          </DropdownMenuItem>
          <DropdownMenuItem
            variant="destructive"
            className="h-8 gap-2 text-[13px]"
            onClick={onDelete}
          >
            <Trash2 className="size-[15px]" aria-hidden="true" />
            <span>Delete playlist</span>
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}
