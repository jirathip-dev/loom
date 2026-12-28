use std::error::Error;

fn gap(from: u32, to: u32) -> String {
    if from == to {
        from.to_string()
    } else {
        format!("{from} to {to}")
    }
}

pub(crate) fn wanted(
    there: &[u32],
    first: Option<u32>,
    last: Option<u32>,
) -> Result<Vec<u32>, Box<dyn Error>> {
    let (Some(lowest), Some(highest)) = (there.first(), there.last()) else {
        return Err("there are no frames".into());
    };
    let (first, last) = (first.unwrap_or(*lowest), last.unwrap_or(*highest));
    if first > last {
        return Err(format!("no frame is from {first} to {last}").into());
    }
    let inside = there.iter().filter(|n| (first..=last).contains(*n));
    let frames: Vec<u32> = inside.copied().collect();
    let mut gaps = Vec::new();
    let mut next = Some(first);
    for own in &frames {
        if let Some(next) = next.filter(|next| next < own) {
            gaps.push(gap(next, own - 1));
        }
        next = own.checked_add(1);
    }
    if let Some(next) = next.filter(|next| *next <= last) {
        gaps.push(gap(next, last));
    }
    if gaps.is_empty() {
        return Ok(frames);
    }
    Err(format!("these frames are not there: {}", gaps.join(", ")).into())
}

#[cfg(test)]
mod tests {
    use super::wanted;

    #[test]
    fn a_range_is_given_whole_or_its_gaps_are_told() {
        let there = [10, 11, 12, 14, 18, u32::MAX];
        let given = |first, last| wanted(&there, first, last).map_err(|why| why.to_string());
        assert_eq!(given(Some(10), Some(12)), Ok(vec![10, 11, 12]));
        assert_eq!(given(None, Some(11)), Ok(vec![10, 11]));
        assert_eq!(given(Some(u32::MAX), None), Ok(vec![u32::MAX]));
        for (first, last, gaps) in [
            (Some(8), Some(15), "8 to 9, 13, 15"),
            (Some(12), Some(18), "13, 15 to 17"),
            (Some(20), Some(21), "20 to 21"),
            (None, None, "13, 15 to 17, 19 to 4294967294"),
        ] {
            let why = format!("these frames are not there: {gaps}");
            assert_eq!(given(first, last), Err(why));
        }
        assert!(given(Some(12), Some(10)).is_err());
        assert!(wanted(&[], None, None).is_err());
    }
}
