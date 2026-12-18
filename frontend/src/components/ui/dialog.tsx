'use client'

import { Dialog as DialogPrimitive } from '@base-ui/react/dialog'
import { XIcon } from 'lucide-react'
import { cn } from '@/lib/utils'
import { Button } from '@/components/ui/button'
import { ScrollArea } from '@/components/ui/scroll-area'

const DialogCreateHandle = DialogPrimitive.createHandle

const Dialog = DialogPrimitive.Root

const DialogPortal = DialogPrimitive.Portal

function DialogTrigger(props: DialogPrimitive.Trigger.Props) {
	return <DialogPrimitive.Trigger data-slot="dialog-trigger" {...props} />
}

function DialogClose(props: DialogPrimitive.Close.Props) {
	return <DialogPrimitive.Close data-slot="dialog-close" {...props} />
}

function DialogBackdrop({
	className,
	...props
}: DialogPrimitive.Backdrop.Props) {
	return (
		<DialogPrimitive.Backdrop
			className={cn(
				'fixed inset-0 z-50 bg-black/32 backdrop-blur-sm transition-all duration-200 data-ending-style:opacity-0 data-starting-style:opacity-0',
				className
			)}
			data-slot="dialog-backdrop"
			{...props}
		/>
	)
}

function DialogViewport({
	className,
	...props
}: DialogPrimitive.Viewport.Props) {
	return (
		<DialogPrimitive.Viewport
			className={cn(
				'fixed inset-0 z-50 grid grid-rows-[1fr_auto_3fr] justify-items-center p-4',
				className
			)}
			data-slot="dialog-viewport"
			{...props}
		/>
	)
}

function DialogPopup({
	className,
	children,
	showCloseButton = true,
	bottomStickOnMobile = true,
	centered = false,
	viewportClassName,
	viewportStyle,
	...props
}: DialogPrimitive.Popup.Props & {
	showCloseButton?: boolean
	bottomStickOnMobile?: boolean
	/** Vertically center in the viewport instead of the default top-weighted placement. */
	centered?: boolean
	/** Extra classes for the positioning viewport, e.g. a full-screen phone layout. */
	viewportClassName?: string
	/** Inline style for the positioning viewport, e.g. to follow the keyboard. */
	viewportStyle?: React.CSSProperties
}) {
	const stickToBottom = bottomStickOnMobile && !centered

	return (
		<DialogPortal>
			<DialogBackdrop />
			<DialogViewport
				className={cn(
					centered && 'grid-rows-[1fr_auto_1fr]',
					stickToBottom &&
						'max-sm:grid-rows-[1fr_auto] max-sm:p-0 max-sm:pt-12',
					viewportClassName
				)}
				style={viewportStyle}
			>
				<DialogPrimitive.Popup
					className={cn(
						'-translate-y-[calc(1.25rem*var(--nested-dialogs))] relative row-start-2 flex max-h-full min-h-0 w-full min-w-0 max-w-lg scale-[calc(1-0.1*var(--nested-dialogs))] flex-col rounded-2xl border bg-popover not-dark:bg-clip-padding text-popover-foreground opacity-[calc(1-0.1*var(--nested-dialogs))] shadow-lg/5 transition-[scale,opacity,translate] duration-200 ease-in-out will-change-transform before:pointer-events-none before:absolute before:inset-0 before:rounded-[calc(var(--radius-2xl)-1px)] before:shadow-[0_1px_--theme(--color-black/6%)] data-nested:data-ending-style:translate-y-8 data-nested:data-starting-style:translate-y-8 data-nested-dialog-open:origin-top data-ending-style:scale-98 data-starting-style:scale-98 data-ending-style:opacity-0 data-starting-style:opacity-0 dark:before:shadow-[0_-1px_--theme(--color-white/6%)]',
						stickToBottom &&
							'max-sm:max-w-none max-sm:rounded-none max-sm:border-x-0 max-sm:border-t max-sm:border-b-0 max-sm:opacity-[calc(1-min(var(--nested-dialogs),1))] max-sm:data-ending-style:translate-y-4 max-sm:data-starting-style:translate-y-4 max-sm:before:hidden max-sm:before:rounded-none max-sm:[--popup-safe-bottom:var(--safe-area-bottom)] max-sm:not-has-data-[slot=dialog-footer]:pb-(--safe-area-bottom)',
						className
					)}
					data-slot="dialog-popup"
					{...props}
				>
					{children}
					{showCloseButton && (
						<DialogPrimitive.Close
							aria-label="Close"
							className="absolute end-2 top-2"
							render={<Button size="icon" variant="ghost" />}
						>
							<XIcon />
						</DialogPrimitive.Close>
					)}
				</DialogPrimitive.Popup>
			</DialogViewport>
		</DialogPortal>
	)
}

function DialogHeader({ className, ...props }: React.ComponentProps<'div'>) {
	return (
		<div
			className={cn(
				'flex flex-col gap-2 p-6 in-[[data-slot=dialog-popup]:has([data-slot=dialog-panel])]:pb-3 max-sm:pb-4',
				className
			)}
			data-slot="dialog-header"
			{...props}
		/>
	)
}

function DialogFooter({
	className,
	variant = 'default',
	...props
}: React.ComponentProps<'div'> & {
	variant?: 'default' | 'bare'
}) {
	return (
		<div
			className={cn(
				'flex flex-col-reverse gap-2 px-6 sm:flex-row sm:justify-end sm:rounded-b-[calc(var(--radius-2xl)-1px)]',
				variant === 'default' &&
					'border-t bg-muted/72 pt-4 pb-[calc(1rem+var(--popup-safe-bottom,0px))]',
				variant === 'bare' &&
					'in-[[data-slot=dialog-popup]:has([data-slot=dialog-panel])]:pt-3 pt-4 pb-[calc(1.5rem+var(--popup-safe-bottom,0px))]',
				className
			)}
			data-slot="dialog-footer"
			{...props}
		/>
	)
}

function DialogTitle({ className, ...props }: DialogPrimitive.Title.Props) {
	return (
		<DialogPrimitive.Title
			className={cn(
				'font-heading font-semibold text-xl leading-none',
				className
			)}
			data-slot="dialog-title"
			{...props}
		/>
	)
}

function DialogDescription({
	className,
	...props
}: DialogPrimitive.Description.Props) {
	return (
		<DialogPrimitive.Description
			className={cn('text-muted-foreground text-sm', className)}
			data-slot="dialog-description"
			{...props}
		/>
	)
}

function DialogPanel({
	className,
	scrollFade = true,
	...props
}: React.ComponentProps<'div'> & { scrollFade?: boolean }) {
	return (
		<ScrollArea scrollFade={scrollFade}>
			<div
				className={cn(
					'px-6 in-[[data-slot=dialog-popup]:has([data-slot=dialog-header])]:pt-1 in-[[data-slot=dialog-popup]:not(:has([data-slot=dialog-header]))]:pt-6 in-[[data-slot=dialog-popup]:not(:has([data-slot=dialog-footer]))]:pb-6! in-[[data-slot=dialog-popup]:not(:has([data-slot=dialog-footer].border-t))]:pb-1 pb-6',
					className
				)}
				data-slot="dialog-panel"
				{...props}
			/>
		</ScrollArea>
	)
}

export {
	DialogCreateHandle,
	Dialog,
	DialogTrigger,
	DialogPortal,
	DialogClose,
	DialogBackdrop,
	DialogBackdrop as DialogOverlay,
	DialogPopup,
	DialogPopup as DialogContent,
	DialogHeader,
	DialogFooter,
	DialogTitle,
	DialogDescription,
	DialogPanel,
	DialogViewport,
}
