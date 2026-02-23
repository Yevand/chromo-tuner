use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use pitch_calc::Hz;
use pitch_detection::detector::PitchDetector;
use pitch_detection::detector::mcleod::McLeodDetector;
use ratatui::crossterm::{
    event::{self, Event, KeyCode},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{prelude::*, widgets::*};
use std::{io, sync::mpsc, time::Duration};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // --- 1. Audio Setup ---
    let host = cpal::default_host();
    let device = host.default_input_device().expect("No mic found");
    let config = device.default_input_config()?;
    let sample_rate = config.sample_rate() as usize;
    let (tx, rx) = mpsc::channel::<Vec<f32>>();

    let _stream = device.build_input_stream(
        &config.into(),
        move |data: &[f32], _| {
            let _ = tx.send(data.to_vec());
        },
        |err| eprintln!("Audio Error: {}", err),
        None,
    )?;
    _stream.play()?;

    // --- 2. TUI Setup ---
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    // --- 3. Processing State ---
    let mut detector = McLeodDetector::new(2048, 1024);
    let mut accumulation_buffer = Vec::new();
    let mut current_note = String::from("-");
    let mut current_freq: f32 = 0.0;
    let mut offset: f32 = 0.0;

    // --- 4. Main UI Loop ---
    loop {
        terminal.draw(|f| {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .margin(2)
                .constraints([Constraint::Length(3), Constraint::Min(0)].as_ref())
                .split(f.area());

            // Top Bar: Note Display
            let is_in_tune = offset.abs() < 2.0;
            let note_style = if is_in_tune {
                Style::default().fg(Color::Green)
            } else {
                Style::default().fg(Color::Yellow)
            };

            let title_block = Block::default()
                .borders(Borders::ALL)
                .title(" CLI Chromatic Tuner ");

            let note_text =
                Paragraph::new(format!(" NOTE: {} ({:.2} Hz)", current_note, current_freq))
                    .block(title_block)
                    .style(note_style)
                    .alignment(Alignment::Center);
            f.render_widget(note_text, chunks[0]);

            // Center: Tuning Gauge
            // Gauge expects a value 0-100. We map -50c..+50c to 0..100.
            let gauge_val = ((offset + 50.0).clamp(0.0, 100.0)) as u16;
            let gauge = Gauge::default()
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title(" Tuning Offset (Flat <-> Sharp) "),
                )
                .gauge_style(Style::default().fg(if is_in_tune {
                    Color::Green
                } else {
                    Color::Red
                }))
                .percent(gauge_val)
                .label(format!("{:.1} cents", offset));
            f.render_widget(gauge, chunks[1]);
        })?;

        // B. Process Audio Data (Non-blocking)
        while let Ok(chunk) = rx.try_recv() {
            accumulation_buffer.extend(chunk);
            if accumulation_buffer.len() >= 2048 {
                let slice = &accumulation_buffer[..2048];
                let sum_sq: f32 = slice.iter().map(|&x| x * x).sum();
                let rms = (sum_sq / 2048.0).sqrt();

                if rms > 0.001 {
                    if let Some(pitch) = detector.get_pitch(slice, sample_rate, 0.1, 0.7) {
                        if pitch.clarity > 0.7 {
                            current_freq = pitch.frequency as f32;
                            let step = Hz(current_freq).to_step();
                            let lo = step.to_letter_octave();
                            current_note = format!("{:?}{}", lo.letter(), lo.octave());
                            offset = (step.0 - step.0.round()) * 100.0;
                        }
                    }
                }
                accumulation_buffer.drain(0..1024);
            }
        }

        // C. Check for Exit Key
        if event::poll(Duration::from_millis(10))? {
            if let Event::Key(key) = event::read()? {
                if key.code == KeyCode::Char('q') {
                    break;
                }
            }
        }
    }

    // --- 5. Restoration ---
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    Ok(())
}

/*
===============================================================================
                    HOW THIS PITCH DETECTOR WORKS (RATATUI VERSION)
===============================================================================

1. AUDIO CAPTURE & THREADING (CPAL + MPSC)
   - Audio Thread: A high-priority callback captures raw PCM samples.
   - Communication: We use an MPSC channel (Multi-Producer Single-Consumer).
     The audio thread 'sends' chunks, and the main thread 'receives' them.
   - Non-blocking Receive: Unlike the CLI version, we use `rx.try_recv()`.
     This prevents the UI from freezing while waiting for audio data.



2. DSP PIPELINE (RMS & MPM)
   - Accumulation: Audio chunks are gathered into a 2048-sample window.
   - Noise Gate (RMS): We calculate Root Mean Square to filter out silence.
   - McLeod Pitch Method: Instead of FFT, MPM uses auto-correlation to find
     the fundamental frequency. This is more accurate for musical instruments.
   - Clarity Check: We only update the UI if the sound is "periodic" enough
     (clarity > 0.7), ignoring random noise.



3. MUSICAL CALCULATION (Logarithmic Scaling)
   - Step Conversion: Frequency (Hz) is converted to a "Step" (MIDI float).
   - Cent Offset: We calculate the distance between the detected step and
     the rounded "perfect" step.
   - Math: (Detected_Step - Rounded_Step) * 100.0 = Cents (+/-).



4. TUI RENDERING (Ratatui + Crossterm)
   - Raw Mode: We take full control of the terminal, disabling standard
     input/output echoes so we can draw custom graphics.
   - The Frame Loop: The UI re-draws at a high refresh rate (determined by the
     poll duration). It splits the terminal into a Layout (Vertical chunks).
   - Widgets:
     * Paragraph: Displays the current Note and Frequency.
     * Gauge: Visualizes the 'Cents' offset on a scale of 0 to 100
       (mapping -50c to 0% and +50c to 100%).

5. CLEAN SHUTDOWN
   - Alternate Screen: The app runs on a "secondary" terminal buffer to avoid
     cluttering your command history.
   - Restoration: Upon pressing 'q', we explicitly disable raw mode and leave
     the alternate screen to return the terminal to its original state.
===============================================================================
*/
