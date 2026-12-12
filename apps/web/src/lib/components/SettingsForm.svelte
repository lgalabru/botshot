<script lang="ts">
	// The settings form, generated from the catalog's field list. Nothing here knows a game's
	// fields: every `SettingField.kind` is drawn from its description alone.
	import type { Choice, SettingField, Settings } from '../api/types.ts';
	import { groupFields, listLength, parseInput, setValue, validate } from '../settings-form.ts';

	let {
		fields,
		values = $bindable(),
		disabled = false,
		showProblems = true
	}: { fields: SettingField[]; values: Settings; disabled?: boolean; showProblems?: boolean } = $props();

	const uid = $props.id();
	const groups = $derived(groupFields(fields));
	const problems = $derived(validate(fields, values));

	function set(field: SettingField, raw: string | boolean) {
		values = setValue(fields, values, field.key, parseInput(field, raw));
	}

	function setItem(field: SettingField, index: number, value: string) {
		const list = [...((values[field.key] as string[]) ?? [])];
		list[index] = value;
		values = setValue(fields, values, field.key, list);
	}

	function itemLabel(field: SettingField, index: number): string {
		const source = fields.find((f) => f.key === field.length_from);
		// "Heats" -> "Heat 2": the list follows that setting, so its items are named after it.
		const noun = source ? source.label.replace(/s$/i, '') : 'Item';
		return `${noun} ${index + 1}`;
	}

	const unavailable = (choices: Choice[] | null) => (choices ?? []).filter((c) => !c.available);
	const id = (field: SettingField, suffix = '') => `${uid}-${field.key}${suffix}`;
</script>

<div class="settings">
	{#each groups as group (group.name)}
		<fieldset class="group" {disabled}>
			<legend>{group.name}</legend>
			{#each group.fields as field (field.key)}
				{@const problem = showProblems ? problems[field.key] : undefined}
				{@const value = values[field.key]}
				<div class="field" data-setting={field.key}>
					{#if field.kind === 'bool'}
						<label class="check">
							<input
								type="checkbox"
								checked={value === true}
								onchange={(e) => set(field, e.currentTarget.checked)}
								aria-describedby={field.help ? id(field, '-help') : undefined}
							/>
							{field.label}
						</label>
					{:else if field.kind === 'choice' && (field.choices?.length ?? 0) <= 4}
						<span class="label" id={id(field, '-label')}>{field.label}</span>
						<div class="radios" role="radiogroup" aria-labelledby={id(field, '-label')} aria-invalid={problem ? 'true' : undefined}>
							{#each field.choices ?? [] as choice (choice.value)}
								<label class={['radio', { off: !choice.available }]}>
									<input
										type="radio"
										name={id(field)}
										value={choice.value}
										checked={value === choice.value}
										disabled={!choice.available}
										onchange={() => set(field, choice.value)}
									/>
									<span>
										<span class="choice-label">{choice.label}{#if !choice.available}{' '}<span class="tag">not available</span>{/if}</span>
										{#if choice.note}<span class="note">{choice.note}</span>{/if}
									</span>
								</label>
							{/each}
						</div>
					{:else if field.kind === 'choice'}
						<label for={id(field)}>{field.label}</label>
						<select id={id(field)} value={value as string} onchange={(e) => set(field, e.currentTarget.value)} aria-invalid={problem ? 'true' : undefined}>
							{#each field.choices ?? [] as choice (choice.value)}
								<option value={choice.value} disabled={!choice.available}>{choice.label}{choice.available ? '' : ' (not available)'}</option>
							{/each}
						</select>
						{#each unavailable(field.choices) as c (c.value)}<span class="note">{c.label} is not available{c.note ? `: ${c.note}` : '.'}</span>{/each}
					{:else if field.kind === 'choice_list'}
						{@const length = listLength(field, values) ?? (Array.isArray(value) ? value.length : 0)}
						<span class="label" id={id(field, '-label')}>{field.label}</span>
						<div class="list" role="group" aria-labelledby={id(field, '-label')}>
							{#each Array.from({ length }, (_, i) => i) as i (i)}
								{@const item = Array.isArray(value) ? value[i] : undefined}
								<label class="item">
									<span>{itemLabel(field, i)}</span>
									<select value={item} onchange={(e) => setItem(field, i, e.currentTarget.value)}>
										{#each field.choices ?? [] as choice (choice.value)}
											<option value={choice.value} disabled={!choice.available}>{choice.label}{choice.available ? '' : ' (not available)'}</option>
										{/each}
									</select>
									{#if field.choices?.find((c) => c.value === item)?.note}
										<span class="note">{field.choices?.find((c) => c.value === item)?.note}</span>
									{/if}
								</label>
							{/each}
						</div>
						{#each unavailable(field.choices) as c (c.value)}<span class="note">{c.label} is not available{c.note ? `: ${c.note}` : '.'}</span>{/each}
					{:else if field.kind === 'text'}
						<label for={id(field)}>{field.label}</label>
						<textarea id={id(field)} rows="2" value={value as string} oninput={(e) => set(field, e.currentTarget.value)} aria-describedby={field.help ? id(field, '-help') : undefined}></textarea>
					{:else}
						<label for={id(field)}>{field.label}{#if field.unit}{' '}<span class="muted">({field.unit})</span>{/if}</label>
						<input
							id={id(field)}
							type="number"
							inputmode={field.kind === 'int' ? 'numeric' : 'decimal'}
							min={field.min ?? undefined}
							max={field.max ?? undefined}
							step={field.step ?? (field.kind === 'int' ? 1 : 'any')}
							value={typeof value === 'number' && Number.isFinite(value) ? value : ''}
							oninput={(e) => set(field, e.currentTarget.value)}
							aria-invalid={problem ? 'true' : undefined}
							aria-describedby={[field.help ? id(field, '-help') : '', problem ? id(field, '-problem') : ''].join(' ').trim() || undefined}
						/>
					{/if}
					{#if field.help}<span class="help" id={id(field, '-help')}>{field.help}</span>{/if}
					{#if problem}<span class="problem" id={id(field, '-problem')} role="alert">{problem}</span>{/if}
				</div>
			{/each}
		</fieldset>
	{/each}
</div>

<style>
	.settings {
		display: grid;
		gap: 1rem;
		grid-template-columns: repeat(auto-fit, minmax(17rem, 1fr));
		align-items: start;
	}
	.group {
		border: 1px solid var(--border);
		border-radius: var(--radius);
		padding: 0.75rem 0.9rem 0.9rem;
		margin: 0;
		display: grid;
		gap: 0.9rem;
		min-width: 0;
	}
	legend {
		font-weight: 650;
		padding: 0 0.35rem;
		font-size: 0.85rem;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--text-2);
	}
	.label {
		font-weight: 550;
		font-size: 0.9rem;
	}
	.check {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}
	.radios {
		display: grid;
		gap: 0.35rem;
	}
	.radio {
		display: flex;
		gap: 0.5rem;
		align-items: flex-start;
		font-weight: 400;
		padding: 0.35rem 0.5rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}
	.radio:has(input:checked) {
		border-color: var(--accent);
		background: color-mix(in srgb, var(--accent) 8%, transparent);
	}
	.radio.off {
		color: var(--text-2);
		border-style: dashed;
	}
	.radio input {
		margin-top: 0.2rem;
	}
	.radio > span {
		display: grid;
	}
	.choice-label {
		font-weight: 550;
	}
	.note {
		font-size: 0.8rem;
		color: var(--text-2);
	}
	.list {
		display: grid;
		gap: 0.5rem;
	}
	.item {
		display: grid;
		gap: 0.2rem;
		font-weight: 400;
	}
	.item > span:first-child {
		font-size: 0.82rem;
		color: var(--text-2);
	}
</style>
