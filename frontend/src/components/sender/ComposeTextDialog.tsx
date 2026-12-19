import { type KeyboardEvent, useRef, useState } from 'react'
import { useVisualViewportHeight } from '@/hooks/use-visual-viewport-height'
import { MAX_MESSAGE_BYTES, textByteLength } from '@/lib/text-item'
import { useTranslation } from '../../i18n/react-i18next-compat'
import { Button } from '../ui/button'
import { Dialog, DialogClose, DialogPopup, DialogTitle } from '../ui/dialog'

interface ComposeTextDialogProps {
	open: boolean
	onOpenChange: (open: boolean) => void
	/** The text being edited; omit to compose a new one. */
	initialText?: string
	/** Resolves once the text is in the selection; a rejection keeps the dialog open. */
	onSubmit: (text: string) => Promise<void>
}

const IS_APPLE = /Mac|iPhone|iPad/.test(navigator.userAgent)

/**
 * Where text to send is typed or pasted. A full-screen sheet on phones, with
 * its actions on top so the keyboard never covers them; a modal elsewhere.
 */
export function ComposeTextDialog({
	open,
	onOpenChange,
	initialText,
	onSubmit,
}: ComposeTextDialogProps) {
	const textareaRef = useRef<HTMLTextAreaElement>(null)
	// Only phones follow the keyboard; the modal is laid out by CSS.
	const visible = useVisualViewportHeight(open)

	return (
		<Dialog open={open} onOpenChange={onOpenChange}>
			<DialogPopup
				showCloseButton={false}
				bottomStickOnMobile={false}
				initialFocus={textareaRef}
				viewportClassName="max-sm:bottom-auto max-sm:top-(--compose-top) max-sm:h-(--compose-height) max-sm:grid-rows-[auto_1fr] max-sm:overflow-hidden max-sm:p-0"
				viewportStyle={
					{
						'--compose-top': `${visible?.offsetTop ?? 0}px`,
						'--compose-height': visible ? `${visible.height}px` : '100dvh',
					} as React.CSSProperties
				}
				className="max-sm:row-start-1 max-sm:h-(--compose-height) max-sm:max-w-none max-sm:rounded-none max-sm:border-0 max-sm:before:hidden"
				style={
					{
						'--compose-height': visible ? `${visible.height}px` : '100dvh',
					} as React.CSSProperties
				}
			>
				{/* Lives only while the popup does, so each opening starts fresh. */}
				<ComposeBody
					textareaRef={textareaRef}
					initialText={initialText}
					onSubmit={onSubmit}
					onDone={() => onOpenChange(false)}
				/>
			</DialogPopup>
		</Dialog>
	)
}

function ComposeBody({
	textareaRef,
	initialText,
	onSubmit,
	onDone,
}: {
	textareaRef: React.RefObject<HTMLTextAreaElement>
	initialText?: string
	onSubmit: (text: string) => Promise<void>
	onDone: () => void
}) {
	const { t } = useTranslation()
	// Fixed at mount: saving an edit drops the old item, and the title must
	// not flip while the dialog fades out.
	const [isEditing] = useState(initialText !== undefined)
	const [text, setText] = useState(initialText ?? '')
	const [isSaving, setIsSaving] = useState(false)
	const [failed, setFailed] = useState(false)

	const canSubmit = text.trim().length > 0 && !isSaving
	// UTF-8 is at most 3 bytes per UTF-16 unit, so short text skips the encode.
	const isLong =
		text.length * 3 > MAX_MESSAGE_BYTES &&
		textByteLength(text) > MAX_MESSAGE_BYTES

	const submit = async () => {
		if (!canSubmit) return
		setIsSaving(true)
		setFailed(false)
		try {
			await onSubmit(text)
			onDone()
		} catch (error) {
			console.error('Failed to add text:', error)
			setFailed(true)
			setIsSaving(false)
		}
	}

	const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
		// Plain Enter stays a newline: this is prose, not a one-line field.
		if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
			event.preventDefault()
			void submit()
		}
	}

	const title = isEditing
		? t('common:sender.text.editTitle')
		: t('common:sender.text.title')
	const submitLabel = isEditing
		? t('common:sender.text.save')
		: t('common:sender.text.add')

	return (
		<form
			className="flex min-h-0 min-w-0 flex-1 flex-col"
			onSubmit={(event) => {
				event.preventDefault()
				void submit()
			}}
		>
			<div className="flex items-center gap-2 max-sm:border-b max-sm:px-2 max-sm:pt-[calc(--spacing(2)+var(--safe-area-top))] max-sm:pb-2 sm:p-6 sm:pb-4">
				<DialogClose
					render={
						<Button type="button" variant="ghost" className="sm:hidden" />
					}
				>
					{t('common:cancel')}
				</DialogClose>
				{/* `truncate` clips at the line box, so it needs room for descenders. */}
				<DialogTitle className="min-w-0 flex-1 truncate leading-normal max-sm:text-center max-sm:text-base">
					{title}
				</DialogTitle>
				<Button type="submit" disabled={!canSubmit} className="sm:hidden">
					{submitLabel}
				</Button>
			</div>

			<div className="flex min-h-0 flex-1 flex-col gap-2 sm:px-6 sm:pb-4">
				<textarea
					ref={textareaRef}
					value={text}
					onChange={(event) => setText(event.currentTarget.value)}
					onKeyDown={handleKeyDown}
					placeholder={t('common:sender.text.placeholder')}
					aria-label={title}
					dir="auto"
					spellCheck
					// 16px keeps iOS from zooming the page on focus.
					className="w-full resize-none overflow-y-auto bg-transparent text-base text-foreground outline-none placeholder:text-muted-foreground max-sm:min-h-0 max-sm:flex-1 max-sm:px-4 max-sm:py-3 sm:field-sizing-content sm:max-h-[min(60dvh,28rem)] sm:min-h-36 sm:rounded-lg sm:border sm:border-input sm:bg-background sm:px-3 sm:py-2 sm:text-sm sm:focus-visible:border-ring sm:focus-visible:ring-[3px] sm:focus-visible:ring-ring/24 dark:sm:bg-input/32"
				/>
				{(isLong || failed) && (
					<p
						role={failed ? 'alert' : 'status'}
						className={`text-xs max-sm:px-4 max-sm:pb-[calc(--spacing(2)+var(--safe-area-bottom))] ${failed ? 'text-destructive-foreground' : 'text-muted-foreground'}`}
					>
						{failed
							? t('common:sender.text.addFailed')
							: t('common:sender.text.longTextAsFile')}
					</p>
				)}
			</div>

			<div className="flex items-center gap-2 border-t bg-muted/72 px-6 py-4 max-sm:hidden sm:rounded-b-[calc(var(--radius-2xl)-1px)]">
				<p className="min-w-0 flex-1 truncate text-muted-foreground text-xs">
					{t('common:sender.text.shortcutHint', {
						shortcut: IS_APPLE ? '⌘ Return' : 'Ctrl+Enter',
					})}
				</p>
				<DialogClose render={<Button type="button" variant="ghost" />}>
					{t('common:cancel')}
				</DialogClose>
				<Button type="submit" disabled={!canSubmit}>
					{submitLabel}
				</Button>
			</div>
		</form>
	)
}
