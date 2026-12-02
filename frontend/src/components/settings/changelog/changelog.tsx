import { useTranslation } from '../../../i18n'
import {
	BUNDLED_CHANGELOG,
	type ChangelogEntry,
} from '../../../lib/bundled-changelog'
import { VERSION } from '../../../lib/version'
import { ReleaseNotesView } from '../../common/release-notes-view'
import {
	Accordion,
	AccordionItem,
	AccordionPanel,
	AccordionTrigger,
} from '../../ui/accordion'
import { Badge } from '../../ui/badge'
import { Frame, FramePanel } from '../../ui/frame'

function formatDate(date: string, language: string): string {
	// Local midnight, so the day shown is the day written in the file.
	const day = new Date(`${date}T00:00:00`)
	if (Number.isNaN(day.getTime())) return date
	const options = { dateStyle: 'medium' } as const
	try {
		return day.toLocaleDateString(language, options)
	} catch {
		// A locale directory name the runtime doesn't know as a BCP 47 tag.
		return day.toLocaleDateString(undefined, options)
	}
}

function ReleaseRow({ entry }: { entry: ChangelogEntry }) {
	const { t, i18n } = useTranslation()
	return (
		<AccordionItem value={entry.version}>
			<AccordionTrigger className="items-center px-5">
				<span className="flex min-w-0 flex-1 flex-col gap-x-3 gap-y-0.5 sm:flex-row sm:items-baseline">
					<span className="flex min-w-0 flex-wrap items-baseline gap-x-2 gap-y-0.5">
						<span className="font-semibold tabular-nums">v{entry.version}</span>
						{entry.title && (
							<span className="text-muted-foreground">{entry.title}</span>
						)}
						{entry.version === VERSION && (
							<Badge variant="secondary" className="self-center">
								{t('settings.changelog.current')}
							</Badge>
						)}
					</span>
					{entry.date && (
						<span className="font-normal text-muted-foreground text-xs sm:ms-auto">
							{formatDate(entry.date, i18n.language)}
						</span>
					)}
				</span>
			</AccordionTrigger>
			<AccordionPanel className="px-5">
				<ReleaseNotesView markdown={entry.notes} />
			</AccordionPanel>
		</AccordionItem>
	)
}

/** Every release's notes, newest first; they ship with the app. */
export function Changelog() {
	const { t } = useTranslation()

	return (
		<Frame>
			{BUNDLED_CHANGELOG.length === 0 ? (
				<FramePanel>
					<p className="text-muted-foreground text-sm">
						{t('settings.changelog.empty')}
					</p>
				</FramePanel>
			) : (
				<FramePanel className="p-0">
					<Accordion multiple>
						{BUNDLED_CHANGELOG.map((entry) => (
							<ReleaseRow key={entry.version} entry={entry} />
						))}
					</Accordion>
				</FramePanel>
			)}
		</Frame>
	)
}
