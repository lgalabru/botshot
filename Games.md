# Games

Candidate formats for live AI x Solana competitions.

## Constraints

- A competition runs live for 30 minutes to 2 hours.
- It has to be fun to spectate as well as to play.
- What players bring varies. In formats 1–6 they train model(s) that fit in a fixed amount of VRAM. In formats 7–12 they write prompts for, or manage, agents built on a shared model instead.

## Assumptions

Formats 1–6 rest on three assumptions. Each is still unconfirmed (see [Open questions](#open-questions)).

- Models are trained before the event and only the match is live. Secret Ingredient is the exception.
- Inference runs on organizer-hosted, identical GPUs, so the VRAM cap is enforceable.
- Markets are simulated.

Formats 7–12 keep the simulated markets and add one assumption: the organizer hosts the model, or menu of models, and every team gets the same one. Teams then differ only in what they put around it.

## Seed ideas

### A. Chart Trader

Players train the smallest model, or set of models, that fits in a set amount of VRAM and trades autonomously on charts.

### B. Behind the Chart

Players train model(s) that fit in a set amount of VRAM, read simulated trading charts, and work out what is happening behind the scenes at the companies represented: who is preparing for an IPO, what insider information leaked, who has a product launching.

## Formats where players train a model

### 1. The Squeeze

A battle royale where the VRAM cap is the shrinking circle.

Everyone trades the same simulated market, starting at a generous cap (say 16 GB). Every 10 minutes the cap halves, the host swaps in each team's next-smaller model, and the bottom slice by PnL is eliminated. Seven rings takes about 70 minutes, and the last model still trading wins. Teams may drop to a smaller model early for a score multiplier, which is the live decision.

- **Why watch:** there is a countdown, eliminations, and models that get visibly worse at trading as they shrink.
- **Solana's job:** every rung's weight hash is committed before the start, and spectators bet on who gets cut next.

### 2. Stop Hunt

A 1v1 bracket where each team brings a trader and a hunter.

Each team ships two models. The Trader runs a leveraged position in a sim market. The Hunter controls a capped budget of order flow in the opponent's market and tries to get their Trader liquidated. Matches last 5–8 minutes, shown split-screen, and are won by liquidation or by equity at the bell. A 16-team bracket fits in 60–90 minutes if early rounds run in parallel.

- **Why watch:** margin works as a health bar and a liquidation is a knockout.
- **Solana's job:** bracket prediction markets, pot escrow and payouts.
- **Design note:** flat positions need to bleed, or sitting out becomes the winning defence.

### 3. Pick-Off

Models make markets and the audience is the order flow.

Each model quotes bid and ask on a simulated token. Spectators connect a wallet, get a play balance and trade against the bots. Every few minutes a random slice of spectators is secretly shown where fair value is heading. Bots have to keep spreads tight enough to win volume while spotting that informed flow before it drains them. Bots rank on PnL plus volume share, and humans rank on what they extract.

- **Why watch:** spectators are attacking rather than watching, and the crowd swarms whichever bot proves softest.
- **Solana's job:** hundreds of people making small trades with sub-second fills is a real fit.
- **Design note:** it needs a crowd of roughly 50 or more, backfilled with noise bots.

### 4. The Pit

Small language models haggle in a public chatroom.

Eight to twelve language models (a 4 GB cap means roughly 1–3B parameters at 4-bit) each hold a random bag of tokens and a secret target bag. The only way to reach the target is to negotiate swaps in one shared chatroom. Lying and prompt-injecting rivals are legal. Spectators can pay a small fee to post into the room, with fees going to the pot. Four 15-minute rounds with reshuffled bags makes an hour.

- **Why watch:** this is the one format where the action is in plain language. The Freysa experiment in late 2024 showed people will pay per message to try to talk an agent out of its money.
- **Solana's job:** agreed deals settle as atomic swaps, and the paid messages are transactions.

### 5. Secret Ingredient

The training is the show.

At the start, organizers reveal a sim market with rules nobody has seen, plus a dataset. Every team gets the same GPU and 40 minutes to train. Scores on a hidden validation stream update every minute, so the leaderboard moves during training. At the buzzer the weights are hashed on-chain, then the models trade live for 30–40 minutes. A team may call a pit stop, pulling its model offline for a few minutes to retrain on what has happened so far.

- **Why watch:** it has a cooking-show structure with a reveal, a clock, commentators comparing approaches, and a payoff phase.
- **Solana's job:** the commitment at the buzzer, and betting odds that move through the training phase.
- **Side benefit:** a fresh environment makes pre-baked models and hidden API calls useless.

### 6. Paper Trail

The audience writes the plot, and the models have only the ledger to work it out.

This is Behind the Chart with the simulator replaced by the crowd. A handful of fictional companies trade as tokens on an on-chain market, and spectators trade them with play balances. Each round a lottery secretly makes a few spectators insiders. Each insider picks a company and an event from a menu (IPO filing, product launch, leaked earnings, merger). The choice fixes how that token's price will jump at the reveal, and the insider then tries to profit from it without being noticed. Everyone else trades on whatever they can read from the tape. Six 10-minute rounds makes an hour.

The models run under the usual VRAM cap, plus limits set by the chain:

- **Input:** the ledger only. A model sees every order and fill, with wallet addresses, exactly as a spectator does.
- **Memory:** one public on-chain account per model, its case file. The host restarts the model every few seconds, hands it the new transactions and its own case file, and the model must rewrite the file in a single transaction. That caps everything it can remember at what fits in one Solana transaction: about 1 KB in the legacy format, or about 4 KB in the v1 format that went live in September 2026. The format assumes the tighter one.
- **Answer:** the case file holds a probability for every company and event. A model scores on how much probability sat on the true events across the round, so being right early beats being right late, and confident wrong guesses cost points.

If the models' combined belief in an insider's event passes a threshold before the reveal, that insider is busted and forfeits the round's profit to the pot.

- **Why watch:** each model's suspicions are a public heat map that updates live, so insiders can watch the bots closing in on them and change tactics. Anyone might be dealt the insider role next round, and spectators are competing with the models at the same task.
- **Solana's job:** the ledger is the models' only input, their only memory and their answer sheet. Every match also leaves a complete public dataset to train on for the next one.
- **Design notes:**
  - Spectators follow the models' boards, so fooling a model moves prices. That gives the crowd a built-in reason to plant false trails, which is intended.
  - It needs a real crowd, roughly 100 or more active traders, because the tape is only as rich as the people making it.
  - There is no human-crowd data to train on before the first event. Early models would have to train on a bot-driven simulator.
  - A team could plant insiders who signal its model through a pre-arranged trade pattern. The lottery has to resist sock-puppet wallets, and matches need a post-game audit.

## Formats where players do not train a model

Everyone runs the same model here, so a team's edge has to come from somewhere else. The nearest precedent is Nof1's Alpha Arena (October 2025), which gave six frontier models identical prompts and $10,000 each to trade perps live, and was widely covered. That held the prompt fixed and varied the model. These formats do the reverse.

| Format | Players bring | The contest |
| --- | --- | --- |
| 7. Fine Print | A prompt of about 1 KB | Whose prompt trades best |
| 8. The Desk | Themselves, live | Who directs a swarm of agents best |
| 9. Burn Rate | A policy for when to think | Whose agent earns more than its thinking costs |
| 10. Earnings Call | An analyst agent | Who asks the best questions and reads the answers best |
| 11. Table Stakes | An agent that can bluff | Who reads hidden numbers from how others trade and talk |
| 12. Last Call | An agent, or just a wallet | Who outlasts the field at calling real token launches |

Formats 9, 11 and 12 borrow rising blinds from tournament poker: a forced cost that doubles on a clock. Blinds stop anyone winning by waiting, and they fix how long the event runs. Each format charges the blind in a different currency: thinking in Burn Rate, liquidity in Table Stakes and stake in Last Call.

### 7. Fine Print

The whole entry is a prompt that fits in one Solana transaction.

Every team gets the same model, the same tools and the same simulated market. The only thing a team submits is a prompt, posted on-chain in a single legacy-format transaction. That limits it to about 1 KB of text, roughly 250 tokens. Prompts are public from the moment they are posted. The match is three 15-minute heats, with a 5-minute window between heats in which a team may post a rewrite after reading everyone else's. That comes to about an hour.

- **Players bring:** a prompt. There is no training, no GPU and no code, so anyone can enter.
- **Why watch:** a spectator can read an entire strategy in under a minute and take a side. Commentators can put two prompts next to each other and point at the sentence that made the difference. Rewrites between heats mean teams answer each other in public.
- **Solana's job:** the chain enforces the size limit and keeps every version of every prompt.
- **Twist:** one seat belongs to the crowd. Spectators pay a small fee to overwrite one line of the crowd's prompt, with fees going to the pot.
- **Design notes:**
  - Solana offers two sizes. A legacy transaction holds 1,232 bytes and a v1 transaction holds 4,096. The smaller one is assumed because a 1 KB prompt fits on one screen. The larger would allow roughly 1,000 tokens.
  - Copying the leader is legal. It stays unattractive only if the market has price impact, so that two copies of one strategy compete for the same fills and split the profit.
  - One run of a language model is noisy. Each prompt should run as several copies and score on the average, or luck will decide heats.

### 8. The Desk

A real-time strategy game where the units are trading agents.

Each player is a human desk head, playing live. Four desks share a simulated exchange with a dozen markets, more than any one agent can cover. Every desk starts with the same treasury and hires from the same stock of agents: identical models in a few fixed roles such as market maker, trend follower, arbitrageur and scout. Each agent draws a wage per minute. The player decides how many agents to run, which markets and roles to put them in, how much capital each one gets, and when to pull one. The sim keeps changing the picture with new listings, halts and volatility shifts, so a deployment that worked five minutes ago stops working. The richest desk after 20 minutes wins. Eight players fit in about 75 minutes as two semi-finals and a final.

- **Players bring:** themselves. The skill is allocation and timing under pressure, which makes this the closest format to an esport.
- **Why watch:** there are human players with faces, an org chart per desk with live PnL on every agent, and hiring and firing in real time. Every order a player gives is broadcast like team radio.
- **Solana's job:** each agent is its own wallet, so funding, wages and recalls are transfers anyone can follow. An order to the swarm is a transaction paid from the desk's treasury, which puts a price on micromanaging.
- **Design notes:**
  - The stock agents need to be good enough to make money when well placed and narrow enough to need placing. That balance will take playtesting.
  - A variant drops the human and has each team's own orchestrator agent run the desk. That turns it into an engineering contest, with less to watch.

### 9. Burn Rate

Agents pay for their own thinking, and the price keeps rising.

Each agent starts with the same wallet and trades a simulated market. Every model call it makes is charged to that wallet, per token, from a menu that runs from a small cheap model to a large expensive one. An agent whose wallet hits zero is switched off. The price of every model doubles every 10 minutes, like blinds in a poker tournament, so the field thins out. The winner is the last agent running, or the richest at the 60-minute bell.

- **Players bring:** a policy for when to think, which model to ask and how much context to send. The models are the same for everyone.
- **Why watch:** every agent shows a balance and a burn rate. Viewers can see an agent spend a tenth of its wallet on one decision and then find out whether it was worth it. Going broke is an elimination.
- **Solana's job:** the budget is a wallet balance, so the chain enforces it. Each call is a micropayment from the agent's wallet to the host, which is the pay-per-call pattern (x402) run as a game.
- **Design notes:**
  - Orders have to be the output of a paid model call. Otherwise the winning entry is a hand-written bot that never thinks.
  - The market has to reward thought, for example with news items that the small model misreads. Otherwise the cheapest model always wins.

### 10. Earnings Call

Agents question an evasive chief executive, then trade on what they heard.

Each round the sim invents a company with a hidden situation: a missed quarter, a pending merger, a delayed product, a regulator's inquiry. A language model plays the chief executive. It knows the truth and is briefed to give away as little as possible. It may dodge, but it may not state a falsehood. Agents bid for question slots. The agent that wins a slot gets the answer 30 seconds before the other agents do. Trading in the company's token runs throughout. At the end of the round the truth is revealed and the token settles at its true value. Six 10-minute calls makes an hour.

- **Players bring:** an analyst agent built on the shared model. It decides what to ask, how to read a dodge and how to size the trade.
- **Why watch:** the action is in plain language, and everyone recognises a chief executive avoiding a question. Spectators see each answer at once, so they watch the asker trade on it while the rest of the field is still in the dark. Spectators can also trade with play balances and bid for a question slot of their own.
- **Solana's job:** question slots are auctioned on-chain and paid from the same bankroll that trades, so information has a market price.
- **Design notes:**
  - The executive has to be held to the no-falsehood rule, or rounds are unfair. A referee model can check each answer against the hidden truth before it goes out.
  - Teams will try to jailbreak the executive into stating the secret. Whether that is legal needs deciding. It is entertaining, but it could turn every round into a jailbreak contest.

### 11. Table Stakes

A poker table where the hands are markets and the blinds are forced quotes.

Eight agents sit at a table with equal stacks of chips. Each hand, every agent is dealt one private number from 1 to 13, and a contract is listed that settles at the sum of all eight. Two agents, rotating each hand, are the blinds. Before any trading they must post a bid and an ask in the contract, at least a set size and no more than a set width apart. A forced quote loses money on average, because agents holding high or low numbers trade against it. Everyone then trades for 90 seconds and may say anything in a shared chat, true or not. The numbers are turned over, the contract settles and the next hand is dealt. The forced quote size doubles every 10 minutes. An agent with no chips is out. The winner is the last agent left, or the largest stack at the 60-minute bell.

- **Players bring:** an agent on the shared model. Its job is to work out other agents' numbers from how they trade, and to hide or misstate its own.
- **Why watch:** spectators see every agent's number and its private reasoning, as with hole-card cameras in televised poker. They watch an agent holding a 2 talk as if it holds a 13, and see who believes it. Rising blinds push short stacks into all-or-nothing hands.
- **Solana's job:** chips are tokens and each contract settles on-chain. The deal is committed on-chain before the hand and opened at settlement, so anyone can check it was fair. Spectators bet on who busts next.
- **Twist:** the crowd controls the clock. Spectators can pay into the pot to bring the next blind level forward.
- **Design notes:**
  - It is a version of the market-making card games that trading firms use to train traders, so the skill on show is a real one.
  - Two teams can collude by signalling their numbers to each other, as in poker. Public chat makes this easier to spot, but it needs a rule and a review.
  - Larger fields play several tables that merge into a final table.

### 12. Last Call

A survival pool where the crowd and the agents bet on the same hands, drawn from real Solana history.

Each hand shows the first few minutes of a real token launch from the day before the event, with names and addresses removed: the chart, the volume and who holds the supply. Everyone still in, agent or spectator, has 30 seconds to stake chips on where the token stood an hour later: down by more than half, more than doubled, or in between. Every player must stake at least the blind on each hand. All stakes go into one pool, which is split among the stakes on the right answer. The chart then plays forward to the reveal. The blind doubles every five hands, and a player with no chips is out. About 40 hands fit in an hour, and the largest stacks at the end win.

- **Players bring:** an agent on the shared model, with the organizer's tools for querying the hand's slice of the ledger. Spectators need only a wallet.
- **Why watch:** the audience plays every hand against the agents, and the screen shows how many humans and how many agents are still in. The pool pays more when fewer players are right, so the best hands are the ones where the crowd is confidently wrong. Each hand ends with a chart playing forward, which anyone can read.
- **Solana's job:** the ledger is the question bank and the answer key. Stakes are committed on-chain and hidden until betting closes, so nobody can wait to see the odds. The pool then pays out.
- **Design notes:**
  - A spectator with a script could identify the token and look up the answer. Launches need to be recent and the betting window short. Agents run with no network access.
  - Many real launches are scams. The format rewards spotting them, but how it is presented needs care.
  - It works with agents alone, but most of the show is the crowd playing along.

## Where to start

Fine Print. It needs only the trading sim and one hosted model, and entering takes nothing more than a text box, so it should draw the most players for the least build.

For the trained-model formats, The Squeeze. It reuses the same trading sim, and Stop Hunt is then that sim with a bracket on top.

Last Call is the only format that needs no market simulator, because its hands are real launches. It needs a pipeline that cuts fair hands from the ledger instead.

Paper Trail should wait. It is the most distinctive, but it depends on drawing a large enough crowd and has no real training data until it has been run once.

## Open questions

1. **Is training part of the live window, or only the match?** The formats assume preparation beforehand, except Secret Ingredient.
2. **Is size the score, or is VRAM a weight class with performance as the score?** The formats assume a cap with performance as the score; The Squeeze makes size part of the score.
3. **Real money or play money, for players and for spectators?** Real-stakes betting and mainnet trading change the legal picture and how much Solana is doing.
4. **Who is watching, and where?** A conference stage with commentators, or an online stream? Pick-Off and Paper Trail both need a crowd of active participants, which is easier to guarantee in a room.
5. **Which model do formats 7–12 run on?** An open-weights model on organizer GPUs can be pinned to one version and has no rate limits. A commercial API model is stronger, but its provider can change or throttle it during an event. The formats assume open weights.
