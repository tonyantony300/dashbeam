import { CaretLeftIcon, ClockCounterClockwiseIcon } from '@phosphor-icons/react'
import type { ReactNode } from 'react'
import { useNavigate } from 'react-router-dom'
import { AppNav, type NavKey } from '@/components/layouts/AppNav'
import { Button } from '@/components/ui/button'
import { useTranslation } from '@/i18n'
import { cn } from '@/lib/utils'
import { usePairedInviteStore } from '@/store/paired-invite-store'

interface ScreenShellProps {
	title: string
	/** Sub-screens show a back button and hide the tab bar. */
	back?: boolean | (() => void)
	nav?: NavKey
	/** Count dots on nav items. Defaults to the pending (dismissed, unanswered) incoming offer on Receive. */
	badge?: Partial<Record<NavKey, number>>
	/** Shown after the title, e.g. a status badge. */
	titleExtra?: ReactNode
	/** Two-column screens: the column grows to max-w-5xl on wide windows, and the action sits at the right, under the second column. */
	wide?: boolean
	/** Shows a history shortcut at the right of the header. */
	history?: boolean | (() => void)
	/** The screen's one primary action (plus at most one secondary), pinned to the bottom. */
	action?: ReactNode
	children: ReactNode
}

/** Screen shell: header · body · primary action. Adapts to its own width (@container), not the window. */
export function ScreenShell({
	title,
	back,
	nav = 'send',
	badge: badgeProp,
	titleExtra,
	wide,
	history,
	action,
	children,
}: ScreenShellProps) {
	const column = cn('mx-auto max-w-xl', wide && '@4xl:max-w-5xl')
	const navigate = useNavigate()
	const { t } = useTranslation()
	const pending = usePairedInviteStore((s) => (s.invite && s.dismissed ? 1 : 0))
	const badge = badgeProp ?? { receive: pending }
	return (
		<div className="@container flex h-full bg-background text-foreground">
			<AppNav active={nav} badge={badge} className="hidden @3xl:flex" />
			<div className="flex min-w-0 flex-1 flex-col">
				<header className="shrink-0 px-3 @3xl:px-8">
					{/* Same column as the body, so the title lines up with the content. */}
					<div className={cn(column, 'flex h-14 items-center gap-1 @3xl:h-16')}>
						{back && (
							<Button
								variant="ghost"
								size="icon"
								aria-label={t('common:settingsScreen.back')}
								onClick={() =>
									typeof back === 'function' ? back() : navigate(-1)
								}
							>
								<CaretLeftIcon />
							</Button>
						)}
						<h1
							className={cn(
								'truncate px-1 font-semibold text-xl @3xl:text-2xl',
								!back && '@3xl:px-0'
							)}
						>
							{title}
						</h1>
						{titleExtra}
						{history && (
							<Button
								variant="ghost"
								size="icon"
								className="ml-auto"
								aria-label={t('common:nav.history')}
								onClick={() =>
									typeof history === 'function'
										? history()
										: navigate('/history')
								}
							>
								<ClockCounterClockwiseIcon />
							</Button>
						)}
					</div>
				</header>
				<main className="flex-1 overflow-y-auto px-4 py-4 @3xl:px-8 @3xl:py-6">
					<div className={cn(column, 'flex flex-col gap-6')}>{children}</div>
				</main>
				{action && (
					<footer className="shrink-0 px-4 pt-2 pb-4 @3xl:px-8">
						<div className={cn(column, 'flex')}>
							<div
								className={cn(
									'flex flex-1 gap-2 *:flex-1',
									wide && '@4xl:ml-auto @4xl:w-80 @4xl:flex-none'
								)}
							>
								{action}
							</div>
						</div>
					</footer>
				)}
				{!back && (
					<AppNav
						active={nav}
						badge={badge}
						variant="bar"
						className="@3xl:hidden"
					/>
				)}
			</div>
		</div>
	)
}
