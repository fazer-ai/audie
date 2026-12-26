use super::*;

fn token(id: i64, word: Option<usize>) -> Token {
    Token { id, word }
}

#[test]
fn a_long_text_is_cut_after_punctuation_in_runs_that_fit() {
    let tokens: Vec<Token> = (0..MOST_PHONEMES * 2 + 37)
        .map(|at| token(if at % 97 == 96 { 4 } else { 50 }, None))
        .collect();
    let cut = runs(&tokens);
    assert_eq!(cut.concat(), tokens);
    let lengths: Vec<usize> = cut.iter().map(|run| run.len()).collect();
    assert_eq!(lengths, [485, 485, 87]);
    // With no punctuation the runs are as long as they can be.
    let tokens = vec![token(50, None); MOST_PHONEMES + 1];
    let lengths: Vec<usize> = runs(&tokens).iter().map(|run| run.len()).collect();
    assert_eq!(lengths, [MOST_PHONEMES, 1]);
    assert_eq!(runs(&tokens[..MOST_PHONEMES]).len(), 1);
    assert!(runs(&[]).is_empty());
}

fn spoken(samples: usize, frames: &[i64]) -> Spoken {
    Spoken {
        audio: vec![0.0; samples],
        frames: frames.to_vec(),
    }
}

#[test]
fn a_phoneme_sounds_after_the_ones_before_it() {
    // Silence of 2, phonemes of 1, 3 and 2, silence of 1: 9 frames.
    let frames = [2, 1, 3, 2, 1];
    let times = |samples| phoneme_times(&spoken(samples, &frames), 3).unwrap();
    assert_eq!(times(5_400), [1_200..1_800, 1_800..3_600, 3_600..4_800]);
    // Within 2% of the audio they are taken as they are, and further away stretched to it.
    assert_eq!(times(5_450), [1_200..1_800, 1_800..3_600, 3_600..4_800]);
    assert_eq!(times(10_800), [2_400..3_600, 3_600..7_200, 7_200..9_600]);
}

#[test]
fn durations_that_make_no_sense_give_no_times() {
    for frames in [&[1, 1][..], &[1, 1, 1, 1], &[1, -1, 5], &[0, 0, 0], &[]] {
        assert_eq!(phoneme_times(&spoken(1_800, frames), 1), None, "{frames:?}");
    }
}

#[test]
fn runs_fade_into_each_other_and_say_where_they_start() {
    let runs = [vec![1.0; 1_000], vec![-1.0; 100], vec![0.5; 700]];
    let mut joiner = Joiner::default();
    let mut whole = Vec::new();
    let mut starts = Vec::new();
    for run in &runs {
        let (start, ready) = joiner.push(run);
        starts.push(start);
        whole.extend(ready);
    }
    whole.extend(joiner.finish());
    // The second fades over all of its 100 samples, and the third over 240.
    assert_eq!(starts, [0, 900, 760]);
    assert_eq!(whole.len(), 760 + 700);
    assert_eq!(whole[759], 1.0);
    assert_eq!(whole[760 + 240..], [0.5; 460]);
    assert!(whole[900 - 1] > whole[900 + 50]);
    // No jump where they meet.
    assert!(
        whole
            .windows(2)
            .all(|pair| (pair[0] - pair[1]).abs() < 0.03)
    );
}

#[test]
fn a_word_takes_the_time_of_all_its_phonemes_even_across_runs() {
    let mut times = WordTimes::default();
    let mut words = Vec::new();
    for (word, time) in [
        (None, 0..5),
        (Some(0), 5..10),
        (Some(0), 10..20),
        (None, 20..30),
        (Some(1), 30..40),
        // The next run starts a little before the end of the last one.
        (Some(1), 38..50),
        (Some(3), 50..60),
    ] {
        words.extend(times.push(&token(50, word), &time));
    }
    assert_eq!(words, [(0, 5..20), (1, 30..50)]);
    assert_eq!(times.finish(Some(3)), None);
    assert_eq!(times.finish(Some(4)), Some((3, 50..60)));
    assert_eq!(times.finish(None), None);
}
