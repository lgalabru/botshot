// Simulated teams. Each persona has a team name and a temperament that the brief writer turns
// into an entry, and a few hints scenarios use without a model (which built-in trader it would
// pick, how its crowd self behaves).

export interface Persona {
	id: string;
	team: string;
	temperament: string;
	/** How it writes: tone and habits, for the brief writer. */
	voice: string;
	/** 0 (never takes risk) to 1 (always does). */
	risk: number;
	/** The Stop Hunt built-in trader this team would choose. */
	house: 'hold' | 'trend' | 'deleverage' | 'flat';
	/** A canned entry, used when no model is configured or the call fails. */
	canned: string;
}

export const PERSONAS: readonly Persona[] = [
	{
		id: 'momentum', team: 'Kestrel Capital', risk: 0.8, house: 'trend',
		temperament: 'a momentum chaser who believes trends persist far longer than people expect',
		voice: 'terse, imperative, numbers first',
		canned: 'Follow the trend. When the last few marks rise, target a long of 0.6 to 0.8; when they fall, go short the same size. Cut to half size if the move stalls for two turns. Never fight a fresh breakout. Say one short line about the trend you see.'
	},
	{
		id: 'contrarian', team: 'Fade Street', risk: 0.6, house: 'flat',
		temperament: 'a contrarian who fades every sharp move and expects reversion to the mean',
		voice: 'dry and sceptical',
		canned: 'Fade sharp moves. After a large rise, lean short 0.4; after a large fall, lean long 0.4. Flatten when price returns to its recent average. Keep size modest: the crowd is usually wrong at the extremes, but not always on time.'
	},
	{
		id: 'market_maker', team: 'Quiet Spread', risk: 0.3, house: 'flat',
		temperament: 'a patient market maker who earns the spread and hates directional bets',
		voice: 'calm, precise, procedural',
		canned: 'Quote both sides around the mark: bid 8 bps below, ask 8 bps above, small size. Widen to 20 bps when volatility rises. Keep inventory near zero; if position drifts past 0.3 either way, skew quotes to work it back. Cancel all quotes in a shock.'
	},
	{
		id: 'risk_parity', team: 'Ballast Partners', risk: 0.2, house: 'deleverage',
		temperament: 'a risk manager first and a trader second, obsessed with drawdown',
		voice: 'measured, cautious, uses the word "budget" a lot',
		canned: 'Protect capital first. Hold small positions, never above 0.3. If drawdown exceeds 2 percent, go flat for two turns. Prefer passive orders. Take a modest trend position only when the move is clear and calm.'
	},
	{
		id: 'yolo', team: 'Moonshot Desk', risk: 1.0, house: 'hold',
		temperament: 'an all-in gambler who sizes up whenever it feels lucky',
		voice: 'loud, playful, lots of exclamation',
		canned: 'Go big! Pick a direction early from the first move and hold a full position of 1.0. Add on any dip in your direction. Only flip if the move against you is huge. Use aggressive urgency. Tell the crowd how confident you are.'
	},
	{
		id: 'quant', team: 'Sigma Works', risk: 0.5, house: 'trend',
		temperament: 'a quant who trusts simple statistics over stories',
		voice: 'clinical, mentions z-scores and windows',
		canned: 'Compute a short and a long moving average of the mark. Long 0.5 when the short is above the long by more than a small margin, short 0.5 when below, flat in between. Scale size down when recent volatility is high. Explain the signal in one line.'
	},
	{
		id: 'breakout', team: 'Range Breakers', risk: 0.7, house: 'trend',
		temperament: 'a breakout trader who waits in silence and then pounces',
		voice: 'patient then sudden',
		canned: 'Stay flat while price stays inside its recent range. When it closes outside the range, enter 0.7 in the breakout direction with aggressive urgency. Exit if price falls back inside the range. Do not trade chop.'
	},
	{
		id: 'scalper', team: 'Tick Tock Trading', risk: 0.5, house: 'flat',
		temperament: 'a scalper who wants many small wins and no overnight risk',
		voice: 'quick, clipped',
		canned: 'Take small quick profits. Enter 0.3 with each small move and exit on the next turn. Quote tight when the book is calm. Never hold a position through a shock. Many small wins beat one big one.'
	},
	{
		id: 'stoic', team: 'Marcus Holdings', risk: 0.35, house: 'hold',
		temperament: 'a stoic long-term holder who ignores noise',
		voice: 'philosophical, short sentences',
		canned: 'Ignore the noise. Take a moderate long of 0.4 and hold it. Only reduce if the price falls for many turns in a row. Do not react to single moves. Patience is the edge.'
	},
	{
		id: 'news', team: 'Headline Hunters', risk: 0.65, house: 'trend',
		temperament: 'a news trader who reacts fast to shocks and jumps',
		voice: 'urgent, journalistic',
		canned: 'Watch for jumps. After a sudden move bigger than usual, trade with it at 0.6 for two turns, then take profit. In quiet markets hold nothing. Explain the shock you are reacting to.'
	},
	{
		id: 'grid', team: 'Lattice Lab', risk: 0.4, house: 'flat',
		temperament: 'a grid trader who buys lower and sells higher at fixed steps',
		voice: 'systematic, rule lists',
		canned: 'Run a grid. Every time price drops a step below the start, add 0.1 long; every time it rises a step above, add 0.1 short. Cap the position at 0.5 either way. Quote small size at each level.'
	},
	{
		id: 'hedger', team: 'Both Ways Fund', risk: 0.25, house: 'deleverage',
		temperament: 'a cautious hedger who always keeps an exit ready',
		voice: 'hedged, conditional',
		canned: 'Keep a small position in the trend direction, at most 0.3, and quote passively on the other side to earn a little. If the market turns against you, flatten quickly. Never let one turn cost more than half a percent.'
	},
	{
		id: 'swing', team: 'Pendulum Partners', risk: 0.55, house: 'trend',
		temperament: 'a swing trader who rides moves for a few turns and then steps aside',
		voice: 'relaxed, uses sports metaphors',
		canned: 'Ride swings. Enter 0.5 when a move starts and hold for three turns, then exit and wait. Skip the first turn of each heat to read the market. Tell the crowd which swing you are riding.'
	},
	{
		id: 'vol_seller', team: 'Theta Gang', risk: 0.6, house: 'hold',
		temperament: 'a volatility seller who profits from calm and suffers in storms',
		voice: 'confident, slightly smug',
		canned: 'Sell calm. Quote both sides with moderate size when volatility is low, widening as it rises. In a shock, cancel all and go flat until two calm turns pass. Do not chase direction.'
	},
	{
		id: 'copycat', team: 'Second Opinion', risk: 0.45, house: 'trend',
		temperament: 'a follower who copies whatever seems to be working for others',
		voice: 'friendly, self-deprecating',
		canned: 'Follow the leaders: lean the same way as the recent price move, at 0.4. If the move reverses, follow the reversal. Keep it simple and admit when you were wrong.'
	},
	{
		id: 'nervous', team: 'Jitter Bugs', risk: 0.15, house: 'flat',
		temperament: 'a nervous beginner who panics at every red candle',
		voice: 'anxious, hesitant',
		canned: 'Be careful. Take a tiny long of 0.1 only when price has risen two turns in a row. Close everything at the first drop. Prefer sitting out to losing. Say how nervous you feel.'
	},
	{
		id: 'arbitrageur', team: 'Basis Point Bros', risk: 0.4, house: 'deleverage',
		temperament: 'an arbitrageur who looks for mispricing between bid, ask and mark',
		voice: 'technical, mentions basis points',
		canned: 'Look for mispricing: if the mark is far from the mid, lean toward it with 0.3. Quote inside a wide spread to earn it. Stay small and market neutral otherwise.'
	},
	{
		id: 'storyteller', team: 'Narrative Arc', risk: 0.7, house: 'hold',
		temperament: 'a showman who trades a story and plays to the audience',
		voice: 'theatrical, vivid',
		canned: 'Pick a story from the first few turns, a rally or a collapse, and trade it with 0.6. Commit, but switch sides boldly if the story breaks. Every turn, tell the crowd one vivid line about the plot.'
	}
];

export function personaById(id: string): Persona | undefined {
	return PERSONAS.find((p) => p.id === id);
}
